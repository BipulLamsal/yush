//! End to end: a story becomes an MP4 with H.264 video and AAC sound of the
//! right length, and a window click is heard within one frame of its cue.
//! Needs ffmpeg/ffprobe on PATH and a GPU adapter (lavapipe in CI).

use std::process::Command;
use yush_scene::Scene;

fn probe(path: &std::path::Path, entries: &str) -> String {
    let out = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-show_entries",
            entries,
            "-of",
            "compact=p=0:nk=1",
        ])
        .arg(path)
        .output()
        .expect("ffprobe runs");
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn story_exports_with_sound_in_sync() {
    yush_export::check_ffmpeg().expect("ffmpeg");
    let script =
        yush_script::parse("world city\nmood night\nsay \"Lights on\"\nlights on\nwait 1").unwrap();
    let scene = Scene::new(yush_timeline::compile(&script));
    let mut r = yush_render::Renderer::new().expect("GPU adapter");
    let out = std::env::temp_dir().join(format!("yush-export-test-{}.mp4", std::process::id()));
    let opts = yush_export::Options {
        fps: 30,
        width: 216,
        crf: 23,
    };
    let mut calls = 0;
    let report =
        yush_export::export_mp4(&scene, &mut r, &out, opts, |_, _| calls += 1).expect("export");
    let frames = yush_export::frame_count(scene.timeline().duration, 30);
    assert_eq!(report.frames, frames);
    assert_eq!(calls, frames);

    let streams = probe(&out, "stream=codec_name,width,height,nb_frames,start_time");
    let lines: Vec<&str> = streams.lines().collect();
    assert_eq!(
        lines[0],
        format!("h264|216|384|0.000000|{frames}"),
        "{streams}"
    );
    assert!(lines[1].starts_with("aac|"), "{streams}");

    // Decode the sound and find the first click: a burst of high
    // frequencies (the drone is low-passed at 700 Hz).
    let pcm = Command::new("ffmpeg")
        .args(["-v", "error", "-i"])
        .arg(&out)
        .args(["-f", "f32le", "-ac", "1", "-ar", "48000", "-"])
        .output()
        .expect("ffmpeg decodes");
    let s: Vec<f32> = pcm
        .stdout
        .chunks(4)
        .map(|b| f32::from_le_bytes(b.try_into().unwrap()))
        .collect();
    let first_click = scene
        .cues()
        .iter()
        .find(|c| c.kind == yush_timeline::CueKind::Click)
        .unwrap()
        .t;
    // Start looking after the say line's whoosh and pops have faded.
    let from = ((first_click - 0.25) * 48000.0) as usize;
    let hf: Vec<f32> = s.windows(2).map(|w| (w[1] - w[0]).abs()).collect();
    let quiet = hf[from..from + 2400].iter().cloned().fold(0.0f32, f32::max);
    let onset = (from + 2400..hf.len())
        .find(|&i| hf[i] > quiet * 3.0 + 0.01)
        .expect("a click in the sound") as f64
        / 48000.0;
    assert!(
        (onset - first_click).abs() <= 1.0 / 30.0,
        "click heard at {onset:.3} s, cue at {first_click:.3} s"
    );
    let _ = std::fs::remove_file(&out);
}
