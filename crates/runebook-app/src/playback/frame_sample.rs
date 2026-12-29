use super::audio::output_rate;
use super::playback_out::open_playback;
use super::*;

#[cfg(test)]
pub(super) fn is_frame_due(presented: u64, elapsed: Duration, interval: Duration) -> bool {
    if interval.is_zero() {
        return true;
    }
    frame_index(elapsed, interval) >= presented
}

#[cfg(test)]
pub(super) fn next_presented(presented: u64, elapsed: Duration, interval: Duration) -> u64 {
    let shown = presented.saturating_add(1);
    if interval.is_zero() {
        return shown;
    }
    frame_index(elapsed, interval).saturating_add(1).max(shown)
}

pub(super) fn frame_index(elapsed: Duration, interval: Duration) -> u64 {
    let step = interval.as_nanos().max(1);
    (elapsed.as_nanos() / step) as u64
}

pub(crate) fn frame_interval(rate: Option<Rate>) -> Duration {
    let Some(rate) = rate.map(output_rate) else {
        return Duration::ZERO;
    };
    let nanos = (1_000_000_000.0 * f64::from(rate.den) / f64::from(rate.num)).round() as u64;
    Duration::from_nanos(nanos.max(1))
}

pub(super) fn parse_rate(text: &str) -> Option<Rate> {
    let (num, den) = text.trim().split_once('/')?;
    let num = num.parse().ok()?;
    let den = den.parse().ok()?;
    if num == 0 || den == 0 {
        return None;
    }
    Some(Rate { num, den })
}

/// Read `ffprobe` compact output. This does not spawn a process.
pub(super) fn parse_probe(text: &str) -> ClipTiming {
    let mut fps = None;
    let mut duration = Duration::ZERO;
    for line in text.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("duration=")
            && let Ok(secs) = rest.parse::<f64>()
            && secs.is_finite()
            && secs > 0.0
        {
            duration = Duration::from_secs_f64(secs);
        }
        if line.contains("codec_type=video")
            && let Some(rate) = line
                .split('|')
                .find_map(|part| part.strip_prefix("avg_frame_rate=").and_then(parse_rate))
        {
            fps = Some(rate);
        }
    }
    ClipTiming { fps, duration }
}

/// Ask `ffprobe` for the length and picture rate. Failure yields an empty timing.
pub(crate) fn probe_timing(path: &Path) -> ClipTiming {
    let Ok(output) = Command::new("ffprobe")
        .arg("-v")
        .arg("error")
        .arg("-show_entries")
        .arg("format=duration:stream=codec_type,avg_frame_rate")
        .arg("-of")
        .arg("compact=p=0")
        .arg(path)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
    else {
        return ClipTiming::default();
    };
    if !output.status.success() {
        return ClipTiming::default();
    }
    parse_probe(&String::from_utf8_lossy(&output.stdout))
}

/// Start `path` at `at`. `muted` silences the speaker and still consumes samples.
/// This does not spawn a shell.
pub(crate) fn start(
    path: &Path,
    href: String,
    kind: ClipKind,
    at: Duration,
    muted: bool,
) -> Result<Started, String> {
    let timing = probe_timing(path);
    open_playback(path, href, kind, at, muted, timing, false)
}

/// Start the clock and the speaker for a clip whose frames are already decoded.
pub(crate) fn start_video(
    path: &Path,
    href: String,
    at: Duration,
    muted: bool,
    timing: ClipTiming,
) -> Result<Started, String> {
    open_playback(path, href, ClipKind::Video, at, muted, timing, true)
}

pub(super) fn pop_sample(
    samples: &Mutex<VecDeque<i16>>,
    done: &AtomicBool,
    drained: &AtomicBool,
    muted: &AtomicBool,
) -> i16 {
    let mut queue = match samples.lock() {
        Ok(queue) => queue,
        Err(err) => err.into_inner(),
    };
    let sample = if let Some(sample) = queue.pop_front() {
        sample
    } else {
        if done.load(Ordering::Acquire) {
            drained.store(true, Ordering::Release);
        }
        0
    };
    if muted.load(Ordering::Relaxed) {
        0
    } else {
        sample
    }
}

pub(super) fn spawn_ffmpeg(args: Vec<OsString>) -> Result<Child, String> {
    match Command::new("ffmpeg")
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
    {
        Ok(child) => Ok(child),
        Err(err) if err.kind() == ErrorKind::NotFound => {
            Err(crate::locale::text("screen.ffmpeg_missing").to_string())
        }
        Err(err) => Err(crate::locale::format(
            "screen.ffmpeg_start",
            &[("err", &err.to_string())],
        )),
    }
}

/// `ffmpeg` arguments that emit one JPEG for each second of `path`.
///
/// The process stops after [`REVIEW_SECONDS`] frames. The path is one argument.
pub(crate) fn sample_args(path: &Path) -> Vec<OsString> {
    vec![
        "-hide_banner".into(),
        "-loglevel".into(),
        "error".into(),
        "-nostdin".into(),
        "-i".into(),
        path.as_os_str().to_os_string(),
        "-an".into(),
        "-vf".into(),
        format!("fps=1,{}", scale_filter(REVIEW_WIDTH)).into(),
        "-frames:v".into(),
        REVIEW_SECONDS.to_string().into(),
        "-pix_fmt".into(),
        "yuvj444p".into(),
        "-q:v".into(),
        "5".into(),
        "-f".into(),
        "image2pipe".into(),
        "-vcodec".into(),
        "mjpeg".into(),
        "pipe:1".into(),
    ]
}

/// Read one frame each second, up to [`REVIEW_SECONDS`].
pub(crate) fn sample_each_second(path: &Path) -> SecondFrames {
    let duration = probe_timing(path).duration;
    let frames = read_second_frames(path);
    SecondFrames {
        shortened: review_was_shortened(duration, frames.len()),
        frames,
    }
}

/// `true` when the review kept a prefix of a longer clip.
pub(crate) fn review_was_shortened(duration: Duration, frames: usize) -> bool {
    duration > Duration::from_secs(REVIEW_SECONDS as u64)
        || (duration.is_zero() && frames >= REVIEW_SECONDS)
}

pub(super) fn read_second_frames(path: &Path) -> Vec<Vec<u8>> {
    let mut child = match spawn_ffmpeg(sample_args(path)) {
        Ok(child) => child,
        Err(_) => return Vec::new(),
    };
    let mut stdout = match take_stdout(&mut child) {
        Ok(stdout) => stdout,
        Err(_) => {
            let _ = child.kill();
            let _ = child.wait();
            return Vec::new();
        }
    };
    let stop = AtomicBool::new(false);
    let mut frames = Vec::new();
    pull_jpegs(&mut stdout, &stop, REVIEW_SECONDS, |jpeg| {
        frames.push(jpeg);
        frames.len() < REVIEW_SECONDS
    });
    drop(stdout);
    let _ = child.kill();
    let _ = child.wait();
    frames
}

/// The first frame of `path`, or nothing when `ffmpeg` cannot read it.
pub(crate) fn poster_jpeg(path: &Path, start: Duration, width: u32) -> Option<Vec<u8>> {
    let mut child = spawn_ffmpeg(poster_args(path, start, width)).ok()?;
    let mut stdout = match take_stdout(&mut child) {
        Ok(stdout) => stdout,
        Err(_) => {
            let _ = child.kill();
            let _ = child.wait();
            return None;
        }
    };
    let mut output = Vec::new();
    let _ = stdout.read_to_end(&mut output);
    let _ = child.wait();
    next_jpeg(&mut output)
}

pub(super) fn take_stdout(child: &mut Child) -> Result<std::process::ChildStdout, String> {
    child
        .stdout
        .take()
        .ok_or_else(|| crate::locale::text("screen.ffmpeg_bare").to_string())
}

pub(super) fn stop_children(children: &mut [Child]) {
    for child in children.iter_mut() {
        let _ = child.kill();
        let _ = child.wait();
    }
}

#[cfg(test)]
pub(super) fn collect_jpegs(mut input: impl Read, stop: &AtomicBool) -> Vec<Vec<u8>> {
    let mut frames = Vec::new();
    pull_jpegs(&mut input, stop, FRAME_LIMIT, |jpeg| {
        frames.push(jpeg);
        true
    });
    frames
}

pub(super) fn pull_jpegs(
    input: &mut impl Read,
    stop: &AtomicBool,
    limit: usize,
    mut on_jpeg: impl FnMut(Vec<u8>) -> bool,
) {
    let mut pending = Vec::new();
    let mut frames = 0usize;
    let mut chunk = [0u8; 64 * 1024];
    while frames < limit && !stop.load(Ordering::Relaxed) {
        let count = match input.read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(count) => count,
        };
        pending.extend_from_slice(&chunk[..count]);
        while frames < limit
            && let Some(jpeg) = next_jpeg(&mut pending)
        {
            frames += 1;
            if !on_jpeg(jpeg) || stop.load(Ordering::Relaxed) {
                return;
            }
        }
    }
}

#[cfg(test)]
pub(super) fn enqueue(slot: &Mutex<VecDeque<Vec<u8>>>, jpeg: Vec<u8>, stop: &AtomicBool) {
    if stop.load(Ordering::Relaxed) {
        return;
    }
    let mut queue = match slot.lock() {
        Ok(queue) => queue,
        Err(err) => err.into_inner(),
    };
    queue.push_back(jpeg);
    while queue.len() > 2 {
        queue.pop_front();
    }
}

/// Width divided by height for a JPEG, from its start-of-frame marker.
pub(crate) fn jpeg_ratio(bytes: &[u8]) -> Option<f32> {
    let mut index = 0;
    while index + 8 < bytes.len() {
        if bytes[index] != 0xFF {
            index += 1;
            continue;
        }
        let marker = bytes[index + 1];
        if marker == 0xC0 || marker == 0xC1 || marker == 0xC2 {
            let height = u16::from_be_bytes([bytes[index + 5], bytes[index + 6]]);
            let width = u16::from_be_bytes([bytes[index + 7], bytes[index + 8]]);
            if width == 0 || height == 0 {
                return None;
            }
            return Some(f32::from(width) / f32::from(height));
        }
        index += 1;
    }
    None
}

pub(super) fn next_jpeg(buf: &mut Vec<u8>) -> Option<Vec<u8>> {
    loop {
        let start = buf.windows(2).position(|pair| pair == [0xFF, 0xD8])?;
        if start > 0 {
            buf.drain(..start);
        }
        if buf.len() < 4 {
            return None;
        }
        let Some(rel) = buf[2..].windows(2).position(|pair| pair == [0xFF, 0xD9]) else {
            if buf.len() > MAX_JPEG {
                let keep = *buf.last()?;
                buf.clear();
                buf.push(keep);
            }
            return None;
        };
        let end = rel + 4;
        if end > MAX_JPEG {
            buf.drain(..2);
            continue;
        }
        let jpeg = buf[..end].to_vec();
        buf.drain(..end);
        return Some(jpeg);
    }
}

pub(super) fn pump_pcm(mut input: impl Read, queue: &Mutex<VecDeque<i16>>, stop: &AtomicBool) {
    let mut pending = Vec::new();
    let mut chunk = [0u8; 8192];
    while !stop.load(Ordering::Relaxed) {
        let count = match input.read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(count) => count,
        };
        pending.extend_from_slice(&chunk[..count]);
        let pairs = pending.len() / 2;
        if pairs == 0 {
            continue;
        }
        let mut samples = Vec::with_capacity(pairs);
        for pair in pending[..pairs * 2].as_chunks::<2>().0 {
            samples.push(i16::from_le_bytes(*pair));
        }
        pending.drain(..pairs * 2);
        while !stop.load(Ordering::Relaxed) && queued(queue) >= MAX_QUEUED {
            thread::sleep(Duration::from_millis(10));
        }
        if stop.load(Ordering::Relaxed) {
            break;
        }
        push_samples(queue, samples);
    }
}

pub(super) fn queued(queue: &Mutex<VecDeque<i16>>) -> usize {
    match queue.lock() {
        Ok(queue) => queue.len(),
        Err(err) => err.into_inner().len(),
    }
}

pub(super) fn push_samples(queue: &Mutex<VecDeque<i16>>, samples: Vec<i16>) {
    let mut queue = match queue.lock() {
        Ok(queue) => queue,
        Err(err) => err.into_inner(),
    };
    queue.extend(samples);
}
