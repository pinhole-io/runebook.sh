use std::path::Path;
use std::time::Duration;

#[cfg(target_os = "linux")]
use super::wayland;
use super::{
    ScreenTarget, ffmpeg_args, ffmpeg_args_macos, focused_output, require_display,
    sources_from_sway, windows_from_text,
};

#[test]
fn ffmpeg_args_use_x11grab_and_do_not_spawn() {
    let args = ffmpeg_args(":0", Path::new("/tmp/note.mp4"), &ScreenTarget::Display);
    let expected: Vec<String> = [
        "-y",
        "-f",
        "x11grab",
        "-framerate",
        "30",
        "-i",
        ":0",
        "-c:v",
        "libx264",
        "-crf",
        "23",
        "-pix_fmt",
        "yuv420p",
        "-preset",
        "ultrafast",
        "/tmp/note.mp4",
    ]
    .into_iter()
    .map(str::to_string)
    .collect();
    assert_eq!(args, expected);
}

#[test]
fn empty_display_is_rejected() {
    assert!(require_display(None).is_err());
    assert!(require_display(Some("")).is_err());
    assert!(require_display(Some("  ")).is_err());
    assert_eq!(require_display(Some(":0")).unwrap(), ":0");
}

#[test]
fn ffmpeg_args_macos_use_avfoundation_and_do_not_spawn() {
    let args = ffmpeg_args_macos(Path::new("/tmp/note.mp4"));
    let format = args.iter().position(|arg| arg == "-f").unwrap();
    let input = args.iter().position(|arg| arg == "-i").unwrap();
    assert!(format < input);
    assert_eq!(args[format + 1], "avfoundation");
    assert_eq!(args[input + 1], "Capture screen 0:none");
    assert_eq!(args.last().map(String::as_str), Some("/tmp/note.mp4"));
    assert!(!args.iter().any(|arg| arg.contains("Firefox")));
}

#[test]
fn window_id_is_an_input_argument() {
    let args = ffmpeg_args(
        ":0",
        Path::new("/tmp/note.mp4"),
        &ScreenTarget::Window(0x2a),
    );
    let window_id = args.iter().position(|arg| arg == "-window_id").unwrap();
    let input = args.iter().position(|arg| arg == "-i").unwrap();
    assert!(window_id < input);
    assert_eq!(args[window_id + 1], "0x2a");
    assert!(!args.iter().any(|arg| arg.contains("Firefox")));
}

#[test]
fn client_list_and_tree_yield_the_titled_window() {
    let clients = "_NET_CLIENT_LIST(WINDOW): window id # 0x2a, 0x3b\n";
    let tree = "\
     0x2a \"Firefox\": (\"firefox\" \"Firefox\")  800x600+10+10  +10+10
     0x3b \"\": (\"x\" \"x\")  10x10+0+0  +0+0
";
    let windows = windows_from_text(clients, tree);
    assert_eq!(windows.len(), 1);
    assert_eq!(windows[0].id, 0x2a);
    assert_eq!(windows[0].title, "Firefox");
}

#[test]
fn sway_tree_yields_one_window_region() {
    let tree = r#"{
            "type": "root",
            "nodes": [{
                "type": "output",
                "name": "DP-1",
                "rect": {"x": 0, "y": 0, "width": 1000, "height": 800},
                "nodes": [{
                    "type": "workspace",
                    "nodes": [
                        {
                            "type": "con",
                            "name": "Firefox",
                            "app_id": "firefox",
                            "visible": true,
                            "rect": {"x": 10, "y": 20, "width": 800, "height": 600},
                            "nodes": []
                        },
                        {
                            "type": "con",
                            "name": "",
                            "app_id": "hidden-title",
                            "visible": true,
                            "rect": {"x": 0, "y": 0, "width": 10, "height": 10},
                            "nodes": []
                        }
                    ]
                }]
            }]
        }"#;
    let sources = sources_from_sway(tree).unwrap();
    assert_eq!(sources.len(), 1);
    assert_eq!(sources[0].title, "Firefox");
    assert_eq!(
        sources[0].target,
        ScreenTarget::Region {
            output: "DP-1".to_string(),
            x: 10,
            y: 20,
            width: 800,
            height: 600,
        }
    );
    assert_eq!(
        focused_output(r#"[{"name":"DP-1","focused":true}]"#).as_deref(),
        Some("DP-1")
    );
}

#[cfg(target_os = "linux")]
#[test]
fn wayland_smoke_writes_a_short_video() {
    if std::env::var_os("RUNEBOOK_WAYLAND_SMOKE").is_none() {
        return;
    }
    let path = std::env::temp_dir().join("runebook-wayland-smoke.mp4");
    let _ = std::fs::remove_file(&path);
    let grab = wayland::Grab::start(path.clone(), ScreenTarget::Display).expect("start");
    std::thread::sleep(Duration::from_millis(500));
    grab.finish();
    let meta = std::fs::metadata(&path).expect("video");
    assert!(meta.len() > 0);
    let _ = std::fs::remove_file(&path);
}
