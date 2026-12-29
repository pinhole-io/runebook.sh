use super::audio::{open_audio, output_rate};
use super::frame_sample::{pop_sample, stop_children};
use super::*;

pub(super) fn open_playback(
    path: &Path,
    href: String,
    kind: ClipKind,
    at: Duration,
    muted: bool,
    timing: ClipTiming,
    clock_only: bool,
) -> Result<Started, String> {
    let stop = Arc::new(AtomicBool::new(false));
    let audio_stop = Arc::new(AtomicBool::new(false));
    let video_done = Arc::new(AtomicBool::new(false));
    let audio_done = Arc::new(AtomicBool::new(false));
    let drained = Arc::new(AtomicBool::new(false));
    let muted = Arc::new(AtomicBool::new(muted));
    let samples = Arc::new(Mutex::new(VecDeque::new()));
    let mut children = Vec::new();
    let mut threads = Vec::new();
    let mut stream = None;
    let mut notice = None;

    match open_audio(
        path,
        at,
        &audio_stop,
        &audio_done,
        &drained,
        &samples,
        &muted,
    ) {
        Ok(audio) => {
            children.push(audio.child);
            threads.push(audio.thread);
            stream = Some(audio.stream);
        }
        Err(err) if kind == ClipKind::Audio => {
            stop.store(true, Ordering::Relaxed);
            stop_children(&mut children);
            for thread in threads.drain(..) {
                let _ = thread.join();
            }
            return Err(err);
        }
        Err(err) => notice = Some(err),
    }

    Ok(Started {
        playback: Playback {
            href,
            kind,
            origin: at,
            started: Instant::now(),
            duration: timing.duration,
            rate: timing.fps.map(output_rate),
            stop,
            audio_stop,
            video_done,
            drained,
            muted,
            clock_only,
            children,
            threads,
            stream,
        },
        notice,
    })
}

impl Playback {
    pub(crate) fn href(&self) -> &str {
        &self.href
    }

    pub(crate) fn duration(&self) -> Duration {
        self.duration
    }

    pub(crate) fn position(&self) -> Duration {
        let at = self.origin.saturating_add(self.started.elapsed());
        if self.duration.is_zero() {
            at
        } else {
            at.min(self.duration)
        }
    }

    pub(crate) fn timing(&self) -> ClipTiming {
        ClipTiming {
            fps: self.rate,
            duration: self.duration,
        }
    }

    pub(crate) fn set_muted(&self, muted: bool) {
        self.muted.store(muted, Ordering::Relaxed);
    }

    pub(crate) fn finished(&self) -> bool {
        if self.clock_done() {
            return true;
        }
        if self.clock_only {
            return false;
        }
        match self.kind {
            ClipKind::Video => {
                self.video_done.load(Ordering::Acquire)
                    && (self.stream.is_none() || self.drained.load(Ordering::Acquire))
            }
            ClipKind::Audio => self.drained.load(Ordering::Acquire),
        }
    }

    pub(super) fn clock_done(&self) -> bool {
        !self.duration.is_zero()
            && self.origin.saturating_add(self.started.elapsed()) >= self.duration
    }
}

impl Drop for Playback {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        self.audio_stop.store(true, Ordering::Relaxed);
        stop_children(&mut self.children);
        self.stream.take();
        for thread in self.threads.drain(..) {
            let _ = thread.join();
        }
    }
}

pub(super) fn build_stream(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    format: SampleFormat,
    samples: &Arc<Mutex<VecDeque<i16>>>,
    done: &Arc<AtomicBool>,
    drained: &Arc<AtomicBool>,
    muted: &Arc<AtomicBool>,
) -> Result<Stream, String> {
    match format {
        SampleFormat::F32 => build_out(device, config, samples, done, drained, muted, write_f32),
        SampleFormat::I16 => build_out(device, config, samples, done, drained, muted, write_i16),
        SampleFormat::U16 => build_out(device, config, samples, done, drained, muted, write_u16),
        _ => Err(crate::locale::text("media.audio_failed").to_string()),
    }
}

pub(super) fn build_out<T>(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    samples: &Arc<Mutex<VecDeque<i16>>>,
    done: &Arc<AtomicBool>,
    drained: &Arc<AtomicBool>,
    muted: &Arc<AtomicBool>,
    write: fn(&mut T, i16),
) -> Result<Stream, String>
where
    T: cpal::SizedSample + 'static,
{
    let samples = Arc::clone(samples);
    let done = Arc::clone(done);
    let drained = Arc::clone(drained);
    let muted = Arc::clone(muted);
    device
        .build_output_stream(
            config,
            move |data: &mut [T], _: &cpal::OutputCallbackInfo| {
                for sample in data.iter_mut() {
                    write(sample, pop_sample(&samples, &done, &drained, &muted));
                }
            },
            |_| {},
            None,
        )
        .map_err(|_| crate::locale::text("media.audio_failed").to_string())
}

pub(super) fn write_f32(sample: &mut f32, value: i16) {
    *sample = f32::from(value) / 32768.0;
}

pub(super) fn write_i16(sample: &mut i16, value: i16) {
    *sample = value;
}

pub(super) fn write_u16(sample: &mut u16, value: i16) {
    *sample = (i32::from(value) + 32768) as u16;
}
