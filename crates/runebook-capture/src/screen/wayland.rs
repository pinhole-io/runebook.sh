//! Copy Wayland frames into `ffmpeg`.
//!
//! The compositor decides whether this client may read the screen.
//! A failed copy returns an error and does not include pixel data.
//! Window titles are never passed to `ffmpeg`.

use crate::CaptureError;

use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::os::fd::{AsFd, BorrowedFd};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use wayland_client::protocol::{wl_buffer, wl_output, wl_registry, wl_shm, wl_shm_pool};
use wayland_client::{Connection, Dispatch, QueueHandle};
use wayland_protocols_wlr::screencopy::v1::client::{
    zwlr_screencopy_frame_v1, zwlr_screencopy_manager_v1,
};

use super::{ScreenTarget, finish, focused_output_name};

const FRAME_WAIT: Duration = Duration::from_millis(33);
const MAX_EDGE: i32 = 8192;

pub(super) struct Grab {
    stop: Arc<AtomicBool>,
    child: Arc<Mutex<Option<Child>>>,
    thread: Option<JoinHandle<()>>,
}

impl Grab {
    pub(super) fn start(
        output: std::path::PathBuf,
        target: ScreenTarget,
    ) -> Result<Self, CaptureError> {
        let (region, output_name) = match target {
            ScreenTarget::Display => (None, focused_output_name()),
            ScreenTarget::Region {
                output,
                x,
                y,
                width,
                height,
            } => (Some((x, y, width, height)), Some(output)),
            ScreenTarget::Window(_) => {
                return Err(CaptureError::WindowOnDisplay);
            }
        };
        let stop = Arc::new(AtomicBool::new(false));
        let child = Arc::new(Mutex::new(None));
        let (ready_tx, ready_rx) = std::sync::mpsc::channel();
        let stop_flag = Arc::clone(&stop);
        let child_slot = Arc::clone(&child);
        let thread = thread::spawn(move || {
            if let Err(err) = record(
                output,
                output_name,
                region,
                stop_flag,
                child_slot,
                ready_tx.clone(),
            ) {
                let _ = ready_tx.send(Err(err));
            }
        });
        match ready_rx.recv_timeout(Duration::from_secs(3)) {
            Ok(Ok(())) => Ok(Self {
                stop,
                child,
                thread: Some(thread),
            }),
            Ok(Err(err)) => {
                stop.store(true, Ordering::Relaxed);
                let _ = thread.join();
                reap(&child);
                Err(err)
            }
            Err(_) => {
                stop.store(true, Ordering::Relaxed);
                let _ = thread.join();
                reap(&child);
                Err(CaptureError::WaylandStart)
            }
        }
    }

    pub(super) fn finish(mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
        reap(&self.child);
    }
}

fn reap(child: &Mutex<Option<Child>>) {
    let child = child.lock().ok().and_then(|mut slot| slot.take());
    if let Some(mut child) = child
        && super::wait_timeout(&mut child, Duration::from_secs(2)).is_none()
    {
        finish(&mut child, Duration::from_secs(3));
    }
}

fn record(
    path: std::path::PathBuf,
    output_name: Option<String>,
    region: Option<(i32, i32, i32, i32)>,
    stop: Arc<AtomicBool>,
    child_slot: Arc<Mutex<Option<Child>>>,
    ready: std::sync::mpsc::Sender<Result<(), CaptureError>>,
) -> Result<(), CaptureError> {
    let conn = Connection::connect_to_env().map_err(|_| CaptureError::WaylandMissing)?;
    let mut queue = conn.new_event_queue();
    let qh = queue.handle();
    let mut state = State::default();
    let _registry = conn.display().get_registry(&qh, ());
    queue
        .roundtrip(&mut state)
        .map_err(|_| CaptureError::WaylandAnswer)?;
    queue
        .roundtrip(&mut state)
        .map_err(|_| CaptureError::WaylandAnswer)?;
    let manager = state.manager.clone().ok_or(CaptureError::WaylandShare)?;
    let shm = state.shm.clone().ok_or(CaptureError::WaylandShare)?;
    let output = pick_output(&state.outputs, output_name.as_deref())?
        .proxy
        .clone();
    let screencopy_version = state.screencopy_version;
    let mut stdin = None;
    let mut mapping: Option<Mapping> = None;
    let mut pool: Option<wl_shm_pool::WlShmPool> = None;
    let mut started_sent = false;

    while !stop.load(Ordering::Relaxed) {
        let started = Instant::now();
        state.frame = FrameState::default();
        let frame = match region {
            Some((x, y, width, height)) => {
                manager.capture_output_region(1, &output, x, y, width, height, &qh, ())
            }
            None => manager.capture_output(1, &output, &qh, ()),
        };
        wait_frame(&mut queue, &mut state, &stop, |frame| {
            frame.buffer_done || frame.failed || (screencopy_version < 3 && frame.have_shm)
        })?;
        if stop.load(Ordering::Relaxed) {
            frame.destroy();
            break;
        }
        if state.frame.failed || !state.frame.have_shm {
            frame.destroy();
            if stdin.is_none() {
                return Err(CaptureError::PixelFormat);
            }
            break;
        }
        let info = state.frame.info()?;
        if mapping
            .as_ref()
            .is_none_or(|current| current.len != info.len)
        {
            let created = Mapping::new(info.len)?;
            let next_pool = shm.create_pool(created.file.as_fd(), info.len as i32, &qh, ());
            if let Some(old) = pool.take() {
                old.destroy();
            }
            pool = Some(next_pool);
            mapping = Some(created);
        }
        let Some(current_pool) = pool.as_ref() else {
            return Err(CaptureError::Frame);
        };
        let buffer = current_pool.create_buffer(
            0,
            info.width,
            info.height,
            info.stride,
            info.format,
            &qh,
            (),
        );
        frame.copy(&buffer);
        wait_frame(&mut queue, &mut state, &stop, |frame| {
            frame.ready || frame.failed
        })?;
        frame.destroy();
        buffer.destroy();
        if stop.load(Ordering::Relaxed) && !state.frame.ready {
            break;
        }
        if state.frame.failed {
            if stdin.is_none() {
                return Err(CaptureError::Copy);
            }
            break;
        }
        if stdin.is_none() {
            let mut child = spawn_ffmpeg(&path, info.width, info.height)?;
            let pipe = child.stdin.take().ok_or(CaptureError::FfmpegFrames)?;
            if let Ok(mut slot) = child_slot.lock() {
                *slot = Some(child);
            }
            stdin = Some(pipe);
        }
        let Some(mapping) = mapping.as_mut() else {
            return Err(CaptureError::Frame);
        };
        let bytes = mapping.bytes()?;
        let Some(pipe) = stdin.as_mut() else {
            return Err(CaptureError::FfmpegFrames);
        };
        let invert = state.frame.y_invert;
        write_frame(pipe, &bytes, info, invert)?;
        if !started_sent {
            let _ = ready.send(Ok(()));
            started_sent = true;
        }
        let elapsed = started.elapsed();
        if elapsed < FRAME_WAIT {
            thread::sleep(FRAME_WAIT - elapsed);
        }
    }
    drop(stdin);
    Ok(())
}

struct OutputInfo {
    proxy: wl_output::WlOutput,
    name: String,
}

struct FrameInfo {
    format: wl_shm::Format,
    width: i32,
    height: i32,
    stride: i32,
    row_bytes: usize,
    len: usize,
}

#[derive(Default)]
struct FrameState {
    format: Option<wl_shm::Format>,
    width: u32,
    height: u32,
    stride: u32,
    y_invert: bool,
    have_shm: bool,
    buffer_done: bool,
    ready: bool,
    failed: bool,
}

impl FrameState {
    fn info(&self) -> Result<FrameInfo, CaptureError> {
        let format = self.format.ok_or(CaptureError::PixelFormat)?;
        let width = i32::try_from(self.width).unwrap_or(0);
        let height = i32::try_from(self.height).unwrap_or(0);
        let stride = i32::try_from(self.stride).unwrap_or(0);
        if width <= 0 || height <= 0 || width > MAX_EDGE || height > MAX_EDGE || stride < width * 4
        {
            return Err(CaptureError::PixelFormat);
        }
        let row_bytes = (width as usize).saturating_mul(4);
        let len = (stride as usize).saturating_mul(height as usize);
        if len == 0 || len > (MAX_EDGE as usize) * (MAX_EDGE as usize) * 4 {
            return Err(CaptureError::PixelFormat);
        }
        Ok(FrameInfo {
            format,
            width,
            height,
            stride,
            row_bytes,
            len,
        })
    }
}

#[derive(Default)]
struct State {
    shm: Option<wl_shm::WlShm>,
    manager: Option<zwlr_screencopy_manager_v1::ZwlrScreencopyManagerV1>,
    screencopy_version: u32,
    outputs: Vec<OutputInfo>,
    frame: FrameState,
}

fn wait_frame(
    queue: &mut wayland_client::EventQueue<State>,
    state: &mut State,
    stop: &AtomicBool,
    until: impl Fn(&FrameState) -> bool,
) -> Result<(), CaptureError> {
    let deadline = Instant::now() + Duration::from_secs(2);
    while !until(&state.frame) && !stop.load(Ordering::Relaxed) {
        if Instant::now() >= deadline {
            return Err(CaptureError::WaylandAnswer);
        }
        queue
            .dispatch_pending(state)
            .map_err(|_| CaptureError::WaylandAnswer)?;
        if until(&state.frame) || stop.load(Ordering::Relaxed) {
            return Ok(());
        }
        let Some(guard) = queue.prepare_read() else {
            continue;
        };
        queue.flush().map_err(|_| CaptureError::WaylandAnswer)?;
        if !wait_readable(guard.connection_fd(), Duration::from_millis(100))? {
            drop(guard);
            continue;
        }
        match guard.read() {
            Ok(_) => {}
            Err(err) if wayland_blocked(&err) => {}
            Err(_) => return Err(CaptureError::WaylandAnswer),
        }
    }
    Ok(())
}

fn wayland_blocked(err: &wayland_client::backend::WaylandError) -> bool {
    matches!(err, wayland_client::backend::WaylandError::Io(err) if err.kind() == std::io::ErrorKind::WouldBlock)
}

fn wait_readable(fd: BorrowedFd<'_>, timeout: Duration) -> Result<bool, CaptureError> {
    let mut fds = [rustix::event::PollFd::new(
        &fd,
        rustix::event::PollFlags::IN,
    )];
    let timespec = rustix::event::Timespec {
        tv_sec: timeout.as_secs() as i64,
        tv_nsec: timeout.subsec_nanos() as _,
    };
    loop {
        match rustix::event::poll(&mut fds, Some(&timespec)) {
            Ok(ready) => return Ok(ready > 0),
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => return Err(CaptureError::WaylandAnswer),
        }
    }
}

fn pick_output<'a>(
    outputs: &'a [OutputInfo],
    name: Option<&str>,
) -> Result<&'a OutputInfo, CaptureError> {
    if let Some(name) = name.filter(|name| !name.is_empty())
        && let Some(output) = outputs.iter().find(|output| output.name == name)
    {
        return Ok(output);
    }
    outputs.first().ok_or(CaptureError::WaylandShare)
}

fn spawn_ffmpeg(path: &std::path::Path, width: i32, height: i32) -> Result<Child, CaptureError> {
    let args = [
        "-y",
        "-f",
        "rawvideo",
        "-pix_fmt",
        "bgra",
        "-video_size",
        &format!("{width}x{height}"),
        "-framerate",
        "30",
        "-i",
        "pipe:0",
        "-c:v",
        "libx264",
        "-crf",
        "23",
        "-pix_fmt",
        "yuv420p",
        "-preset",
        "ultrafast",
        &path.display().to_string(),
    ];
    let mut owned = Vec::with_capacity(args.len());
    for arg in args {
        owned.push(arg.to_string());
    }
    match Command::new("ffmpeg")
        .args(&owned)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        Ok(child) => Ok(child),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Err(CaptureError::FfmpegMissing),
        Err(err) => Err(CaptureError::FfmpegStart(err.to_string())),
    }
}

fn write_frame(
    stdin: &mut impl Write,
    bytes: &[u8],
    info: FrameInfo,
    y_invert: bool,
) -> Result<(), CaptureError> {
    let stride = info.stride as usize;
    let height = info.height as usize;
    if y_invert {
        for row in (0..height).rev() {
            let start = row * stride;
            stdin
                .write_all(&bytes[start..start + info.row_bytes])
                .map_err(|_| CaptureError::FfmpegStopped)?;
        }
    } else {
        for row in 0..height {
            let start = row * stride;
            stdin
                .write_all(&bytes[start..start + info.row_bytes])
                .map_err(|_| CaptureError::FfmpegStopped)?;
        }
    }
    Ok(())
}

struct Mapping {
    file: File,
    len: usize,
}

impl Mapping {
    fn new(len: usize) -> Result<Self, CaptureError> {
        let fd = rustix::fs::memfd_create("runebook-frame", rustix::fs::MemfdFlags::CLOEXEC)
            .map_err(|_| CaptureError::Frame)?;
        let file = File::from(fd);
        let len_u64 = u64::try_from(len).map_err(|_| CaptureError::Frame)?;
        file.set_len(len_u64).map_err(|_| CaptureError::Frame)?;
        Ok(Self { file, len })
    }

    fn bytes(&mut self) -> Result<Vec<u8>, CaptureError> {
        self.file
            .seek(SeekFrom::Start(0))
            .map_err(|_| CaptureError::Frame)?;
        let mut bytes = vec![0; self.len];
        self.file
            .read_exact(&mut bytes)
            .map_err(|_| CaptureError::Frame)?;
        Ok(bytes)
    }
}

fn accepted_format(format: wl_shm::Format) -> bool {
    matches!(format, wl_shm::Format::Xrgb8888 | wl_shm::Format::Argb8888)
}

impl Dispatch<wl_registry::WlRegistry, ()> for State {
    fn event(
        state: &mut Self,
        registry: &wl_registry::WlRegistry,
        event: <wl_registry::WlRegistry as wayland_client::Proxy>::Event,
        (): &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        let wl_registry::Event::Global {
            name,
            interface,
            version,
        } = event
        else {
            return;
        };
        match interface.as_str() {
            "wl_shm" => {
                state.shm = Some(registry.bind(name, version.min(1), qh, ()));
            }
            "zwlr_screencopy_manager_v1" => {
                let bound = version.min(3);
                state.screencopy_version = bound;
                state.manager = Some(registry.bind(name, bound, qh, ()));
            }
            "wl_output" => {
                let proxy = registry.bind(name, version.min(4), qh, ());
                state.outputs.push(OutputInfo {
                    proxy,
                    name: String::new(),
                });
            }
            _ => {}
        }
    }
}

impl Dispatch<wl_output::WlOutput, ()> for State {
    fn event(
        state: &mut Self,
        output: &wl_output::WlOutput,
        event: <wl_output::WlOutput as wayland_client::Proxy>::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let wl_output::Event::Name { name } = event else {
            return;
        };
        if let Some(slot) = state.outputs.iter_mut().find(|slot| slot.proxy == *output) {
            slot.name = name;
        }
    }
}

impl Dispatch<wl_shm::WlShm, ()> for State {
    fn event(
        _: &mut Self,
        _: &wl_shm::WlShm,
        _: <wl_shm::WlShm as wayland_client::Proxy>::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<wl_shm_pool::WlShmPool, ()> for State {
    fn event(
        _: &mut Self,
        _: &wl_shm_pool::WlShmPool,
        _: <wl_shm_pool::WlShmPool as wayland_client::Proxy>::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<wl_buffer::WlBuffer, ()> for State {
    fn event(
        _: &mut Self,
        _: &wl_buffer::WlBuffer,
        _: <wl_buffer::WlBuffer as wayland_client::Proxy>::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<zwlr_screencopy_manager_v1::ZwlrScreencopyManagerV1, ()> for State {
    fn event(
        _: &mut Self,
        _: &zwlr_screencopy_manager_v1::ZwlrScreencopyManagerV1,
        _: <zwlr_screencopy_manager_v1::ZwlrScreencopyManagerV1 as wayland_client::Proxy>::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<zwlr_screencopy_frame_v1::ZwlrScreencopyFrameV1, ()> for State {
    fn event(
        state: &mut Self,
        _: &zwlr_screencopy_frame_v1::ZwlrScreencopyFrameV1,
        event: <zwlr_screencopy_frame_v1::ZwlrScreencopyFrameV1 as wayland_client::Proxy>::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use zwlr_screencopy_frame_v1::Event;
        match event {
            Event::Buffer {
                format,
                width,
                height,
                stride,
            } => {
                if let Ok(format) = format.into_result()
                    && accepted_format(format)
                {
                    state.frame.format = Some(format);
                    state.frame.width = width;
                    state.frame.height = height;
                    state.frame.stride = stride;
                    state.frame.have_shm = true;
                }
            }
            Event::BufferDone => state.frame.buffer_done = true,
            Event::Flags { flags } => {
                state.frame.y_invert = flags.into_result().is_ok_and(|value| value.bits() & 1 != 0);
            }
            Event::Ready { .. } => state.frame.ready = true,
            Event::Failed => state.frame.failed = true,
            Event::LinuxDmabuf { .. } | Event::Damage { .. } => {}
            _ => {}
        }
    }
}
