use super::frame_sample::pump_pcm;
use super::playback_out::build_stream;
use super::*;

pub(super) fn head(path: &Path, start: Duration) -> Vec<OsString> {
    let mut args = vec![
        "-hide_banner".into(),
        "-loglevel".into(),
        "error".into(),
        "-nostdin".into(),
    ];
    push_seek(&mut args, start);
    args.push("-i".into());
    args.push(path.as_os_str().to_os_string());
    args
}

pub(super) fn push_seek(args: &mut Vec<OsString>, start: Duration) {
    let Some(stamp) = seek_stamp(start) else {
        return;
    };
    args.push("-ss".into());
    args.push(stamp.into());
}

pub(super) fn seek_stamp(start: Duration) -> Option<String> {
    if start < Duration::from_millis(50) {
        return None;
    }
    Some(format!("{:.3}", start.as_secs_f64()))
}

pub(super) fn video_filter(rate: Option<Rate>, width: u32) -> String {
    let scale = scale_filter(width);
    match rate.map(output_rate) {
        Some(rate) => format!("fps={}/{},{scale}", rate.num, rate.den),
        None => scale,
    }
}

/// Cap a file rate at 60 fps. Faster files would miss the preview clock.
pub(super) fn output_rate(rate: Rate) -> Rate {
    let fps = f64::from(rate.num) / f64::from(rate.den);
    if fps > 60.0 {
        Rate { num: 60, den: 1 }
    } else {
        rate
    }
}

/// A started clip. `notice` is set when the picture can play and the speaker cannot.
pub(crate) struct Started {
    pub playback: Playback,
    pub notice: Option<String>,
}

pub(super) struct AudioParts {
    pub(super) child: Child,
    pub(super) thread: JoinHandle<()>,
    pub(super) stream: Stream,
}

pub(super) fn open_audio(
    path: &Path,
    start: Duration,
    stop: &Arc<AtomicBool>,
    audio_done: &Arc<AtomicBool>,
    drained: &Arc<AtomicBool>,
    samples: &Arc<Mutex<VecDeque<i16>>>,
    muted: &Arc<AtomicBool>,
) -> Result<AudioParts, String> {
    let host = cpal::default_host();
    let device = host
        .default_output_device()
        .ok_or_else(|| crate::locale::text("media.audio_failed").to_string())?;
    let supported = device
        .default_output_config()
        .map_err(|_| crate::locale::text("media.audio_failed").to_string())?;
    let rate = supported.sample_rate().0;
    let channels = supported.channels();
    if rate == 0 || channels == 0 {
        return Err(crate::locale::text("media.audio_failed").to_string());
    }
    let sample_format = supported.sample_format();
    let config: cpal::StreamConfig = supported.into();

    let mut child = spawn_ffmpeg(audio_args(path, rate, channels, start))?;
    let stdout = match take_stdout(&mut child) {
        Ok(stdout) => stdout,
        Err(err) => {
            let _ = child.kill();
            let _ = child.wait();
            return Err(err);
        }
    };
    let queue = Arc::clone(samples);
    let stop_flag = Arc::clone(stop);
    let done = Arc::clone(audio_done);
    let thread = thread::spawn(move || {
        pump_pcm(stdout, &queue, &stop_flag);
        done.store(true, Ordering::Release);
    });

    let stream = match build_stream(
        &device,
        &config,
        sample_format,
        samples,
        audio_done,
        drained,
        muted,
    ) {
        Ok(stream) => stream,
        Err(err) => {
            stop.store(true, Ordering::Relaxed);
            let _ = child.kill();
            let _ = child.wait();
            let _ = thread.join();
            return Err(err);
        }
    };
    if stream.play().is_err() {
        stop.store(true, Ordering::Relaxed);
        let _ = child.kill();
        let _ = child.wait();
        drop(stream);
        let _ = thread.join();
        return Err(crate::locale::text("media.audio_failed").to_string());
    }
    Ok(AudioParts {
        child,
        thread,
        stream,
    })
}

/// One JPEG for each second of `path`, kept in memory.
///
/// A missing file or a failed `ffmpeg` returns no frames.
pub(crate) struct SecondFrames {
    pub frames: Vec<Vec<u8>>,
    pub shortened: bool,
}
