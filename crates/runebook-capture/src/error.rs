//! Failures from screen recording.
//!
//! A variant names the failure. It does not carry a window sentence.
//! The window maps the variant to text.

/// One screen capture failure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CaptureError {
    /// macOS records the full display only.
    MacosDisplayOnly,
    /// A window region needs a display session that can record it.
    WindowOnDisplay,
    /// The recording file is missing or empty.
    NoVideo,
    /// X11 has no `DISPLAY` value.
    X11Display,
    /// The window list could not be read.
    WindowList,
    /// `ffmpeg` is not installed.
    FfmpegMissing,
    /// `ffmpeg` did not start. The string is the process error.
    FfmpegStart(String),
    /// The Wayland recording thread did not start.
    WaylandStart,
    /// The Wayland display is missing.
    WaylandMissing,
    /// The compositor did not answer.
    WaylandAnswer,
    /// The compositor did not share a frame.
    WaylandShare,
    /// The frame pixel format is not supported.
    PixelFormat,
    /// A frame buffer could not be created.
    Frame,
    /// The frame copy failed.
    Copy,
    /// `ffmpeg` was not ready for a frame.
    FfmpegFrames,
    /// `ffmpeg` stopped reading frames.
    FfmpegStopped,
}
