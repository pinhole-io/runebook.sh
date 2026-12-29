use super::*;

pub(super) fn spawn_ffmpeg(
    path: &std::path::Path,
    width: i32,
    height: i32,
) -> Result<Child, CaptureError> {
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

pub(super) fn write_frame(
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

pub(super) struct Mapping {
    pub(super) file: File,
    pub(super) len: usize,
}

impl Mapping {
    pub(super) fn new(len: usize) -> Result<Self, CaptureError> {
        let fd = rustix::fs::memfd_create("runebook-frame", rustix::fs::MemfdFlags::CLOEXEC)
            .map_err(|_| CaptureError::Frame)?;
        let file = File::from(fd);
        let len_u64 = u64::try_from(len).map_err(|_| CaptureError::Frame)?;
        file.set_len(len_u64).map_err(|_| CaptureError::Frame)?;
        Ok(Self { file, len })
    }

    pub(super) fn bytes(&mut self) -> Result<Vec<u8>, CaptureError> {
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

pub(super) fn accepted_format(format: wl_shm::Format) -> bool {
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
