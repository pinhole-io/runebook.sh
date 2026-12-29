//! Screen recording through `ffmpeg`.
//!
//! Linux X11 uses `x11grab`. Linux Wayland copies frames from the compositor.
//! macOS records the full display with `avfoundation`.
//! Arguments are a list. The Groq API key is never passed to this process.
#![cfg_attr(target_os = "macos", allow(dead_code))]

#[cfg(target_os = "linux")]
mod wayland;

use crate::CaptureError;

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

mod json;

use json::finish;
pub(super) use json::focused_output;
pub use json::sources_from_sway;
#[cfg(target_os = "linux")]
use json::wait_timeout;

/// What the next recording should grab.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ScreenTarget {
    /// The whole display. On Wayland this is the focused output.
    Display,
    /// One X11 window. The value is the window id.
    Window(u64),
    /// One rectangle on a named Wayland output, in output-local pixels.
    Region {
        output: String,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
    },
}

/// One menu row that starts a recording.
pub struct RecordSource {
    pub title: String,
    pub target: ScreenTarget,
}

/// A window the user can record.
pub struct RecordWindow {
    pub id: u64,
    pub title: String,
}

const MAX_WINDOWS: usize = 50;

pub struct ScreenCapture {
    child: Option<Child>,
    output: PathBuf,
    pub file_name: String,
    #[cfg(target_os = "linux")]
    grab: Option<wayland::Grab>,
}

impl ScreenCapture {
    pub fn start(
        output: PathBuf,
        file_name: String,
        target: ScreenTarget,
    ) -> Result<Self, CaptureError> {
        #[cfg(target_os = "linux")]
        if wayland_session() {
            let grab = wayland::Grab::start(output.clone(), target)?;
            return Ok(Self {
                child: None,
                output,
                file_name,
                grab: Some(grab),
            });
        }
        #[cfg(target_os = "macos")]
        {
            if !matches!(target, ScreenTarget::Display) {
                return Err(CaptureError::MacosDisplayOnly);
            }
            let args = ffmpeg_args_macos(&output);
            return spawn_ffmpeg(output, file_name, &args);
        }
        #[cfg(not(target_os = "macos"))]
        {
            if matches!(target, ScreenTarget::Region { .. }) {
                return Err(CaptureError::WindowOnDisplay);
            }
            let display_var = std::env::var("DISPLAY").ok();
            let display = require_display(display_var.as_deref())?;
            let args = ffmpeg_args(display, &output, &target);
            spawn_ffmpeg(output, file_name, &args)
        }
    }

    pub fn stop(mut self) -> Result<(), CaptureError> {
        self.stop_process();
        let meta = std::fs::metadata(&self.output).map_err(|_| CaptureError::NoVideo)?;
        if meta.len() == 0 {
            return Err(CaptureError::NoVideo);
        }
        Ok(())
    }
}

impl ScreenCapture {
    fn stop_process(&mut self) {
        #[cfg(target_os = "linux")]
        if let Some(grab) = self.grab.take() {
            grab.finish();
        }
        if let Some(mut child) = self.child.take() {
            finish(&mut child, Duration::from_secs(5));
        }
    }
}

impl Drop for ScreenCapture {
    fn drop(&mut self) {
        self.stop_process();
    }
}

pub fn require_display(display: Option<&str>) -> Result<&str, CaptureError> {
    match display.map(str::trim).filter(|value| !value.is_empty()) {
        Some(display) => Ok(display),
        None => Err(CaptureError::X11Display),
    }
}

pub fn wayland_session() -> bool {
    std::env::var("WAYLAND_DISPLAY")
        .ok()
        .is_some_and(|value| !value.trim().is_empty())
}

pub fn ffmpeg_args(display: &str, output: &Path, target: &ScreenTarget) -> Vec<String> {
    let mut args = vec![
        "-y".to_string(),
        "-f".to_string(),
        "x11grab".to_string(),
        "-framerate".to_string(),
        "30".to_string(),
    ];
    if let ScreenTarget::Window(id) = target {
        args.push("-window_id".to_string());
        args.push(format!("0x{id:x}"));
    }
    args.extend([
        "-i".to_string(),
        display.to_string(),
        "-c:v".to_string(),
        "libx264".to_string(),
        "-crf".to_string(),
        "23".to_string(),
        "-pix_fmt".to_string(),
        "yuv420p".to_string(),
        "-preset".to_string(),
        "ultrafast".to_string(),
        output.display().to_string(),
    ]);
    args
}

#[cfg(any(target_os = "macos", test))]
fn ffmpeg_args_macos(output: &Path) -> Vec<String> {
    vec![
        "-y".to_string(),
        "-f".to_string(),
        "avfoundation".to_string(),
        "-framerate".to_string(),
        "30".to_string(),
        "-pixel_format".to_string(),
        "uyvy422".to_string(),
        "-i".to_string(),
        "Capture screen 0:none".to_string(),
        "-c:v".to_string(),
        "libx264".to_string(),
        "-crf".to_string(),
        "23".to_string(),
        "-pix_fmt".to_string(),
        "yuv420p".to_string(),
        "-preset".to_string(),
        "ultrafast".to_string(),
        output.display().to_string(),
    ]
}

fn spawn_ffmpeg(
    output: PathBuf,
    file_name: String,
    args: &[String],
) -> Result<ScreenCapture, CaptureError> {
    let mut cmd = Command::new("ffmpeg");
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let child = match cmd.spawn() {
        Ok(child) => child,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            return Err(CaptureError::FfmpegMissing);
        }
        Err(err) => {
            return Err(CaptureError::FfmpegStart(err.to_string()));
        }
    };
    Ok(ScreenCapture {
        child: Some(child),
        output,
        file_name,
        #[cfg(target_os = "linux")]
        grab: None,
    })
}

/// Read the open windows from `xprop` and `xwininfo`.
///
/// # Errors
///
/// Returns [`window_list_error`] when either command fails.
pub fn list_windows() -> Result<Vec<RecordWindow>, CaptureError> {
    let clients = command_stdout("xprop", &["-root", "_NET_CLIENT_LIST"])?;
    let tree = command_stdout("xwininfo", &["-root", "-tree"])?;
    Ok(windows_from_text(&clients, &tree))
}

/// Windows the record menu can offer.
///
/// On X11 the rows come from the window manager. On Wayland they come from
/// `swaymsg` when Sway is running. macOS returns no rows. The menu still
/// offers the full display.
///
/// # Errors
///
/// Returns [`window_list_error`] when the list cannot be read.
pub fn list_record_sources() -> Result<Vec<RecordSource>, CaptureError> {
    #[cfg(target_os = "macos")]
    {
        return Ok(Vec::new());
    }
    #[cfg(not(target_os = "macos"))]
    {
        if wayland_session() {
            let tree = command_stdout("swaymsg", &["-t", "get_tree"])?;
            return sources_from_sway(&tree);
        }
        Ok(list_windows()?
            .into_iter()
            .map(|window| RecordSource {
                title: window.title,
                target: ScreenTarget::Window(window.id),
            })
            .collect())
    }
}

#[cfg(target_os = "linux")]
pub(super) fn focused_output_name() -> Option<String> {
    let text = command_stdout("swaymsg", &["-t", "get_outputs"]).ok()?;
    focused_output(&text)
}

fn command_stdout(program: &str, args: &[&str]) -> Result<String, CaptureError> {
    let output = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        .map_err(|_| CaptureError::WindowList)?;
    if !output.status.success() {
        return Err(CaptureError::WindowList);
    }
    String::from_utf8(output.stdout).map_err(|_| CaptureError::WindowList)
}

pub fn windows_from_text(clients: &str, tree: &str) -> Vec<RecordWindow> {
    let mut windows = Vec::new();
    for id in client_ids(clients) {
        if windows.len() == MAX_WINDOWS {
            break;
        }
        let Some(title) = title_for(tree, id) else {
            continue;
        };
        windows.push(RecordWindow { id, title });
    }
    windows
}

fn client_ids(text: &str) -> Vec<u64> {
    let mut ids = Vec::new();
    for id in hex_ids(text) {
        if id != 0 && !ids.contains(&id) {
            ids.push(id);
        }
    }
    ids
}

fn title_for(tree: &str, id: u64) -> Option<String> {
    for line in tree.lines() {
        let Some(title) = title_on_line(line, id) else {
            continue;
        };
        if !title.trim().is_empty() {
            return Some(title);
        }
    }
    None
}

fn title_on_line(line: &str, id: u64) -> Option<String> {
    let after = hex_ids_with_end(line)
        .find(|(parsed, _)| *parsed == id)
        .map(|(_, end)| end)?;
    let rest = line[after..].trim_start();
    let rest = rest.strip_prefix('"')?;
    let end = rest.find('"')?;
    Some(rest[..end].trim().to_string())
}

fn hex_ids(text: &str) -> impl Iterator<Item = u64> + '_ {
    hex_ids_with_end(text).map(|(id, _)| id)
}

fn hex_ids_with_end(text: &str) -> impl Iterator<Item = (u64, usize)> + '_ {
    let bytes = text.as_bytes();
    let mut index = 0;
    std::iter::from_fn(move || {
        while index + 2 < bytes.len() {
            let start = index;
            index += 1;
            if bytes[start] != b'0' || !matches!(bytes[start + 1], b'x' | b'X') {
                continue;
            }
            if start > 0 && bytes[start - 1].is_ascii_hexdigit() {
                continue;
            }
            let hex_start = start + 2;
            let mut end = hex_start;
            while end < bytes.len() && bytes[end].is_ascii_hexdigit() {
                end += 1;
            }
            if end == hex_start {
                continue;
            }
            let Ok(id) = u64::from_str_radix(&text[hex_start..end], 16) else {
                continue;
            };
            index = end;
            return Some((id, end));
        }
        None
    })
}

#[cfg(test)]
mod tests;
