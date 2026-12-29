use super::*;

#[test]
fn screen_recording_link_is_video() {
    let link = media_link("[screen recording](day-1.mp4)").expect("link");
    assert_eq!(link.label, "screen recording");
    assert_eq!(link.href, "day-1.mp4");
    assert_eq!(link.kind, ClipKind::Video);
}

#[test]
fn angle_bracket_link_is_video() {
    let link = media_link("[screen recording](<my day.mp4>)").expect("link");
    assert_eq!(link.href, "my day.mp4");
    assert_eq!(link.kind, ClipKind::Video);
}

#[test]
fn mp3_link_is_audio() {
    let link = media_link("[lecture](talk.mp3)").expect("link");
    assert_eq!(link.kind, ClipKind::Audio);
}

#[test]
fn a_normal_paragraph_is_not_a_clip() {
    assert!(media_link("A normal paragraph").is_none());
    assert!(media_link("See [screen recording](day-1.mp4) later").is_none());
    assert!(media_link("[shot](photo.png)").is_none());
}

#[test]
fn ffmpeg_args_keep_the_path_as_one_argument() {
    let path = Path::new("my day.mp4");
    let rate = Rate { num: 24, den: 1 };
    let video = video_args(path, Some(rate), Duration::ZERO, 1200);
    let audio = audio_args(path, 48_000, 2, Duration::from_secs(3));
    assert_eq!(arg_after(&video, "-i"), path.as_os_str());
    assert_eq!(arg_after(&audio, "-i"), path.as_os_str());
    assert_eq!(arg_after(&audio, "-ss"), "3.000");
    let poster = poster_args(path, Duration::ZERO, 1200);
    assert_eq!(arg_after(&poster, "-i"), path.as_os_str());
    assert_eq!(arg_after(&poster, "-frames:v"), "1");
    assert_eq!(arg_after(&video, "-q:v"), "1");
    assert_eq!(arg_after(&poster, "-q:v"), "1");
    assert_eq!(arg_after(&video, "-pix_fmt"), "yuvj444p");
    assert_eq!(arg_after(&video, "-flush_packets"), "1");
    assert!(video.iter().any(|arg| arg == "-re"));
    let preload = preload_args(path, Some(rate), 1200);
    assert!(!preload.iter().any(|arg| arg == "-re"));
    assert_eq!(arg_after(&preload, "-q:v"), "1");
    assert_eq!(arg_after(&preload, "-pix_fmt"), "yuvj444p");
    assert_eq!(
        arg_after(&preload, "-vf"),
        "fps=24/1,scale=w='min(1200,iw)':h=-2:flags=lanczos"
    );
    assert!(!video.iter().any(|arg| arg == "-ss"));
    assert_eq!(
        arg_after(&video, "-vf"),
        "fps=24/1,scale=w='min(1200,iw)':h=-2:flags=lanczos"
    );
    assert_eq!(
        arg_after(&poster, "-vf"),
        "scale=w='min(1200,iw)':h=-2:flags=lanczos"
    );
    let fast = video_args(path, Some(Rate { num: 120, den: 1 }), Duration::ZERO, 1200);
    assert!(
        arg_after(&fast, "-vf")
            .to_string_lossy()
            .starts_with("fps=60/1,")
    );
    let wide = video_args(path, Some(rate), Duration::ZERO, 4000);
    assert!(
        arg_after(&wide, "-vf")
            .to_string_lossy()
            .contains("min(1920,iw)")
    );
    let narrow = poster_args(path, Duration::ZERO, 100);
    assert!(
        arg_after(&narrow, "-vf")
            .to_string_lossy()
            .contains("min(320,iw)")
    );
    let sample = sample_args(path);
    assert_eq!(arg_after(&sample, "-i"), path.as_os_str());
    assert_eq!(arg_after(&sample, "-frames:v"), "180");
    assert_eq!(arg_after(&sample, "-q:v"), "5");
    assert!(
        arg_after(&sample, "-vf")
            .to_string_lossy()
            .starts_with("fps=1,")
    );
    assert!(sample.iter().any(|arg| arg == "-an"));
    assert!(!sample.iter().any(|arg| arg == "-re"));
    assert!(!sample.iter().any(|arg| arg == "sh"));
    assert!(video.iter().any(|arg| arg == "image2pipe"));
    assert!(audio.iter().any(|arg| arg == "s16le"));
    assert!(!poster.iter().any(|arg| arg == "sh"));
    assert!(!video.iter().any(|arg| arg == "sh"));
    assert!(!audio.iter().any(|arg| arg == "sh"));
}

#[test]
fn a_long_clip_is_marked_short() {
    assert!(!review_was_shortened(Duration::from_secs(10), 10));
    assert!(!review_was_shortened(Duration::from_secs(180), 180));
    assert!(review_was_shortened(Duration::from_secs(181), 180));
    assert!(review_was_shortened(Duration::ZERO, 180));
    assert!(!review_was_shortened(Duration::ZERO, 0));
}

#[test]
fn frame_width_is_even_and_capped() {
    assert_eq!(frame_width(1200), 1200);
    assert_eq!(frame_width(941), 940);
    assert_eq!(frame_width(100), 320);
    assert_eq!(frame_width(4000), 1920);
}

#[test]
fn jpeg_ratio_reads_the_frame_size() {
    let bytes = [
        0xFF, 0xD8, 0xFF, 0xC0, 0x00, 0x11, 0x08, 0x04, 0x38, 0x07, 0x80,
    ];
    let ratio = jpeg_ratio(&bytes).expect("ratio");
    assert!((ratio - (1920.0 / 1080.0)).abs() < 0.001);
}

#[test]
fn jpeg_frames_split_on_soi_and_eoi() {
    let mut buf = vec![0x00, 0xFF, 0xD8, 0x11, 0xFF, 0xD9, 0xFF, 0xD8];
    let frame = next_jpeg(&mut buf).expect("frame");
    assert_eq!(frame, vec![0xFF, 0xD8, 0x11, 0xFF, 0xD9]);
    assert_eq!(buf, vec![0xFF, 0xD8]);
    assert!(next_jpeg(&mut buf).is_none());
}

#[test]
fn probe_text_reads_rate_and_duration() {
    let timing = parse_probe(
        "codec_type=video|avg_frame_rate=30/1\n\
             codec_type=audio|avg_frame_rate=0/0\n\
             duration=13.933333\n",
    );
    assert_eq!(timing.fps, Some(Rate { num: 30, den: 1 }));
    assert!(parse_rate("0/0").is_none());
    let secs = timing.duration.as_secs_f64();
    assert!((secs - 13.933333).abs() < 0.001);
}

#[test]
fn one_second_at_thirty_fps_shows_thirty_frames() {
    let interval = frame_interval(Some(Rate { num: 30, den: 1 }));
    assert!(interval > Duration::from_millis(30) && interval < Duration::from_millis(40));
    let mut presented = 0u64;
    let mut shown = 0u32;
    let mut elapsed = Duration::ZERO;
    while elapsed < Duration::from_secs(1) {
        if is_frame_due(presented, elapsed, interval) {
            presented = next_presented(presented, elapsed, interval);
            shown += 1;
        }
        elapsed += Duration::from_millis(8);
    }
    assert!((28..=32).contains(&shown), "shown {shown}");
}

#[test]
fn collect_jpegs_stops_at_the_frame_limit() {
    let one = [0xFF, 0xD8, 0x11, 0xFF, 0xD9];
    let mut bytes = Vec::new();
    for _ in 0..FRAME_LIMIT + 5 {
        bytes.extend_from_slice(&one);
    }
    let stop = AtomicBool::new(false);
    let frames = collect_jpegs(bytes.as_slice(), &stop);
    assert_eq!(frames.len(), FRAME_LIMIT);
}

#[test]
fn frame_slot_follows_the_clock() {
    let interval = frame_interval(Some(Rate { num: 30, den: 1 }));
    let slot = frame_slot(Duration::from_millis(500), interval, 30).expect("slot");
    assert!((14..=16).contains(&slot), "slot {slot}");
    assert_eq!(frame_slot(Duration::from_secs(10), interval, 30), Some(29));
    assert!(frame_slot(Duration::ZERO, interval, 0).is_none());
}

#[test]
fn a_full_frame_queue_keeps_the_newest() {
    let slot = Mutex::new(VecDeque::new());
    let stop = AtomicBool::new(false);
    for mark in 0..5u8 {
        enqueue(&slot, vec![mark], &stop);
    }
    let queue = slot.lock().expect("queue");
    assert_eq!(queue.len(), 2);
    assert_eq!(queue[0], vec![3]);
    assert_eq!(queue[1], vec![4]);
}

fn arg_after<'a>(args: &'a [OsString], flag: &str) -> &'a std::ffi::OsStr {
    let index = args.iter().position(|arg| arg == flag).expect(flag);
    args[index + 1].as_os_str()
}
