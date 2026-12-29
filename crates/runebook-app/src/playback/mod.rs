//! Play one vault video or audio file inside the preview.
//!
//! `ffmpeg` writes JPEG frames and PCM. `cpal` plays the PCM. The path is an
//! argument, not a shell string. Errors do not include a filesystem path.

use std::collections::VecDeque;
use std::ffi::OsString;
use std::io::{ErrorKind, Read};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, sync_channel};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{SampleFormat, Stream};
use gpui_kit::{Image, ImageFormat, RenderImage, SvgRenderer};

mod audio;
mod frame_sample;
mod playback_out;

pub(crate) use audio::{SecondFrames, Started};
use audio::{head, push_seek, video_filter};
#[cfg(test)]
use frame_sample::{
    collect_jpegs, enqueue, is_frame_due, next_jpeg, next_presented, parse_probe, parse_rate,
};
use frame_sample::{frame_index, pull_jpegs, spawn_ffmpeg, take_stdout};
pub(crate) use frame_sample::{
    frame_interval, jpeg_ratio, poster_jpeg, probe_timing, sample_each_second, start, start_video,
};
#[cfg(test)]
pub(crate) use frame_sample::{review_was_shortened, sample_args};

const MAX_JPEG: usize = 8 * 1024 * 1024;
const MAX_QUEUED: usize = 48_000 * 2;
/// Most frames kept for one clip. A longer file plays this prefix.
const FRAME_LIMIT: usize = 600;
/// Most seconds a Sight review reads. A longer file reviews this prefix.
pub(crate) const REVIEW_SECONDS: usize = 180;
const REVIEW_WIDTH: u32 = 640;

/// A video or audio file named by a preview row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ClipKind {
    Video,
    Audio,
}

/// A preview row whose only content is a media link.
pub(crate) struct MediaLink {
    pub label: String,
    pub href: String,
    pub kind: ClipKind,
}

/// Parse a row that is only `[label](file)` or `[label](<file>)`.
pub(crate) fn media_link(row: &str) -> Option<MediaLink> {
    let row = row.trim();
    let rest = row.strip_prefix('[')?;
    let (label, rest) = rest.split_once(']')?;
    let rest = rest.strip_prefix('(')?;
    let (href, rest) = split_href(rest)?;
    if !rest.is_empty() {
        return None;
    }
    let label = label.trim();
    let href = href.trim();
    if label.is_empty() || href.is_empty() || href.contains(['\n', '\r']) {
        return None;
    }
    let kind = clip_kind(href)?;
    Some(MediaLink {
        label: label.to_string(),
        href: href.to_string(),
        kind,
    })
}

fn split_href(rest: &str) -> Option<(&str, &str)> {
    if let Some(rest) = rest.strip_prefix('<') {
        let (href, rest) = rest.split_once('>')?;
        let rest = rest.strip_prefix(')')?;
        return Some((href, rest));
    }
    let (href, rest) = rest.split_once(')')?;
    Some((href, rest))
}

fn clip_kind(href: &str) -> Option<ClipKind> {
    let path = href.split(['?', '#']).next().unwrap_or(href);
    let (_, ext) = path.rsplit_once('.')?;
    match ext.to_ascii_lowercase().as_str() {
        "mp4" | "webm" | "mkv" | "mov" => Some(ClipKind::Video),
        "mp3" | "wav" | "ogg" | "m4a" | "flac" => Some(ClipKind::Audio),
        _ => None,
    }
}

/// A frame rate as `num/den` frames per second.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Rate {
    pub num: u32,
    pub den: u32,
}

/// Length and frame rate of a clip. `fps` is absent when the file has no picture.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ClipTiming {
    pub fps: Option<Rate>,
    pub duration: Duration,
}

const MIN_FRAME_WIDTH: u32 = 320;
const MAX_FRAME_WIDTH: u32 = 1920;

/// Even pixel width for one playback frame.
///
/// `raw` is the note width in device pixels. The result stays inside
/// 320..=1920 so the atlas texture matches the window.
pub(crate) fn frame_width(raw: u32) -> u32 {
    (raw & !1).clamp(MIN_FRAME_WIDTH, MAX_FRAME_WIDTH)
}

fn scale_filter(width: u32) -> String {
    format!(
        "scale=w='min({},iw)':h=-2:flags=lanczos",
        frame_width(width)
    )
}

/// One JPEG frame for `path`, sized the same way as playback.
pub(crate) fn poster_args(path: &Path, start: Duration, width: u32) -> Vec<OsString> {
    let mut args = head(path, start);
    args.extend([
        "-an".into(),
        "-vf".into(),
        scale_filter(width).into(),
        "-frames:v".into(),
        "1".into(),
        "-pix_fmt".into(),
        "yuvj444p".into(),
        "-q:v".into(),
        "1".into(),
        "-f".into(),
        "image2pipe".into(),
        "-vcodec".into(),
        "mjpeg".into(),
        "pipe:1".into(),
    ]);
    args
}

/// JPEG frames for `path` at `rate`, starting at `start`.
///
/// `-re` reads the file at its own rate. The `fps` filter is that rate,
/// capped at 60. `width` is the note width in device pixels.
pub(crate) fn video_args(
    path: &Path,
    rate: Option<Rate>,
    start: Duration,
    width: u32,
) -> Vec<OsString> {
    let mut args = vec![
        "-hide_banner".into(),
        "-loglevel".into(),
        "error".into(),
        "-nostdin".into(),
    ];
    push_seek(&mut args, start);
    args.extend([
        "-re".into(),
        "-i".into(),
        path.as_os_str().to_os_string(),
        "-an".into(),
        "-vf".into(),
        video_filter(rate, width).into(),
        "-pix_fmt".into(),
        "yuvj444p".into(),
        "-q:v".into(),
        "1".into(),
        "-f".into(),
        "image2pipe".into(),
        "-vcodec".into(),
        "mjpeg".into(),
        "-flush_packets".into(),
        "1".into(),
        "pipe:1".into(),
    ]);
    args
}

/// Every JPEG for `path`, written as fast as `ffmpeg` can go.
///
/// This is [`video_args`] without `-re`. The clock starts after these frames exist.
pub(crate) fn preload_args(path: &Path, rate: Option<Rate>, width: u32) -> Vec<OsString> {
    video_args(path, rate, Duration::ZERO, width)
        .into_iter()
        .filter(|arg| arg != "-re")
        .collect()
}

/// One decoded playback frame and the JPEG it came from.
pub(crate) struct FilmFrame {
    pub jpeg: Vec<u8>,
    pub image: Arc<RenderImage>,
}

/// Frames ready to play. `duration` is the file length, or the loaded prefix.
pub(crate) struct LoadedFilm {
    pub frames: Vec<FilmFrame>,
    pub timing: ClipTiming,
    pub duration: Duration,
}

/// Read and decode every frame of `path`. `stop` cancels the work.
///
/// This does not open the speaker and does not spawn a shell.
pub(crate) fn load_film(
    path: &Path,
    width: u32,
    renderer: SvgRenderer,
    stop: &AtomicBool,
) -> Result<LoadedFilm, String> {
    let timing = probe_timing(path);
    let mut child = spawn_ffmpeg(preload_args(path, timing.fps, width))?;
    let mut stdout = match take_stdout(&mut child) {
        Ok(stdout) => stdout,
        Err(err) => {
            let _ = child.kill();
            let _ = child.wait();
            return Err(err);
        }
    };
    let frames = decode_stream(&mut stdout, renderer, stop);
    let _ = child.kill();
    let _ = child.wait();
    let interval = frame_interval(timing.fps);
    let duration = film_duration(frames.len(), interval, timing.duration);
    Ok(LoadedFilm {
        frames,
        timing,
        duration,
    })
}

fn film_duration(frames: usize, interval: Duration, file: Duration) -> Duration {
    if frames == FRAME_LIMIT && !interval.is_zero() {
        let loaded = interval.saturating_mul(u32::try_from(frames).unwrap_or(u32::MAX));
        if file.is_zero() || loaded < file {
            return loaded;
        }
    }
    file
}

/// How many JPEGs to decode at once. One thread makes the loader wait on each frame.
fn worker_count() -> usize {
    thread::available_parallelism()
        .map(|count| count.get())
        .unwrap_or(1)
}

/// Read JPEGs from `input` and decode them on several threads.
///
/// Decode starts while `ffmpeg` is still writing. Frame order stays the file order.
fn decode_stream(
    input: &mut impl Read,
    renderer: SvgRenderer,
    stop: &AtomicBool,
) -> Vec<FilmFrame> {
    let workers = worker_count();
    thread::scope(|scope| {
        let mut senders = Vec::with_capacity(workers);
        let mut joins = Vec::with_capacity(workers);
        for _ in 0..workers {
            let (sender, receiver) = sync_channel(2);
            let renderer = renderer.clone();
            joins.push(scope.spawn(move || decode_worker(receiver, renderer, stop)));
            senders.push(sender);
        }
        let mut index = 0usize;
        pull_jpegs(input, stop, FRAME_LIMIT, |jpeg| {
            let sent = senders[index % workers].send((index, jpeg)).is_ok();
            index += 1;
            sent
        });
        drop(senders);
        let mut frames = Vec::new();
        for join in joins {
            if let Ok(part) = join.join() {
                frames.extend(part);
            }
        }
        frames.sort_by_key(|(index, _)| *index);
        frames.into_iter().map(|(_, frame)| frame).collect()
    })
}

fn decode_worker(
    receiver: Receiver<(usize, Vec<u8>)>,
    renderer: SvgRenderer,
    stop: &AtomicBool,
) -> Vec<(usize, FilmFrame)> {
    let mut frames = Vec::new();
    while let Ok((index, jpeg)) = receiver.recv() {
        if stop.load(Ordering::Relaxed) {
            continue;
        }
        let Some(image) = decode_jpeg(&jpeg, &renderer) else {
            continue;
        };
        frames.push((index, FilmFrame { jpeg, image }));
    }
    frames
}

fn decode_jpeg(jpeg: &[u8], renderer: &SvgRenderer) -> Option<Arc<RenderImage>> {
    let source = Image::from_bytes(ImageFormat::Jpeg, jpeg.to_vec());
    source.to_image_data(renderer.clone()).ok()
}

/// The frame to paint at `position`.
pub(crate) fn frame_slot(position: Duration, interval: Duration, len: usize) -> Option<usize> {
    if len == 0 {
        return None;
    }
    let index = if interval.is_zero() {
        0
    } else {
        frame_index(position, interval) as usize
    };
    Some(index.min(len - 1))
}

/// Signed 16-bit little-endian PCM for `path`, starting at `start`.
pub(crate) fn audio_args(path: &Path, rate: u32, channels: u16, start: Duration) -> Vec<OsString> {
    let mut args = head(path, start);
    args.extend([
        "-vn".into(),
        "-ac".into(),
        channels.to_string().into(),
        "-ar".into(),
        rate.to_string().into(),
        "-f".into(),
        "s16le".into(),
        "pipe:1".into(),
    ]);
    args
}

/// One clip. Dropping it stops `ffmpeg` and the speaker.
pub(crate) struct Playback {
    href: String,
    kind: ClipKind,
    origin: Duration,
    started: Instant,
    duration: Duration,
    rate: Option<Rate>,
    stop: Arc<AtomicBool>,
    audio_stop: Arc<AtomicBool>,
    video_done: Arc<AtomicBool>,
    drained: Arc<AtomicBool>,
    muted: Arc<AtomicBool>,
    /// Video frames are already decoded. Finish only when the clock ends.
    clock_only: bool,
    children: Vec<Child>,
    threads: Vec<JoinHandle<()>>,
    stream: Option<Stream>,
}

#[cfg(test)]
mod tests;
