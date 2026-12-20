//! End-to-end checks of the `yush` binary.

use std::process::{Command, Output};

fn yush(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_yush"))
        .args(args)
        .output()
        .unwrap()
}

fn script(name: &str, body: &str) -> String {
    let dir = std::env::temp_dir().join(format!("yush-cli-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join(name);
    std::fs::write(&p, body).unwrap();
    p.to_string_lossy().into_owned()
}

#[test]
fn check_accepts_a_valid_script() {
    let p = script("ok.yush", "world lake\nmood night\nsay \"Hello there\"\n");
    let out = yush(&["check", &p]);
    assert!(out.status.success());
    let stdout = String::from_utf8(out.stdout).unwrap();
    assert!(
        stdout.ends_with("ok. 2 commands, world lake, 4.1 s.\n"),
        "{stdout}"
    );
}

#[test]
fn check_reports_every_error_with_file_and_line() {
    let p = script("bad.yush", "mood noon\nsay \"fine\"\nwait 20\n");
    let out = yush(&["check", &p]);
    assert!(!out.status.success());
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(
        stderr.contains(&format!(
            "{p}: line 1: mood \"noon\" isn't available. Moods: night, dawn, dusk, day, sunset."
        )),
        "{stderr}"
    );
    assert!(
        stderr.contains(&format!("{p}: line 3: wait 20 is too long.")),
        "{stderr}"
    );
    assert!(stderr.ends_with("2 errors found.\n"), "{stderr}");
}

#[test]
fn timeline_prints_json() {
    let p = script("tl.yush", "mood dusk\ncount 0 48 \"hours\"\n");
    let out = yush(&["timeline", &p]);
    assert!(out.status.success());
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["start_mood"], "dusk");
    assert_eq!(v["texts"][0]["kind"], "count");
}

#[test]
fn usage_errors() {
    assert!(!yush(&["check"]).status.success());
    assert!(!yush(&["check", "/no/such/file.yush"]).status.success());
    let out = yush(&["dance"]);
    assert!(
        String::from_utf8(out.stderr)
            .unwrap()
            .starts_with("unknown command \"dance\". Commands: check, timeline, frame, render.")
    );
    assert!(yush(&[]).status.success());
}

#[test]
fn frame_explains_missing_and_bad_options() {
    let p = script("frame.yush", "mood day\nsay \"Hi\"\n");
    let cases: [(&[&str], &str); 5] = [
        (
            &["frame", &p, "-o", "x.png"],
            "yush frame needs a time, like: yush frame story.yush --t 8.6 -o frame.png.",
        ),
        (
            &["frame", &p, "--t", "1"],
            "yush frame needs an output file, like: yush frame story.yush --t 8.6 -o frame.png.",
        ),
        (
            &["frame", &p, "--t", "soon", "-o", "x.png"],
            "--t takes seconds as a number, not \"soon\"",
        ),
        (
            &["frame", &p, "--t", "1", "-o", "x.png", "--width", "333"],
            "--width takes an even number of pixels from 16 to 4320, not \"333\".",
        ),
        (
            &["frame", &p, "--t", "1", "-o", "x.png", "--fast"],
            "unknown option \"--fast\". Options: --t, -o, --width, --no-grain.",
        ),
    ];
    for (args, want) in cases {
        let out = yush(args);
        assert!(!out.status.success(), "{args:?}");
        let stderr = String::from_utf8(out.stderr).unwrap();
        assert!(stderr.contains(want), "{args:?}: {stderr}");
    }
}

#[test]
fn frame_writes_a_png() {
    let p = script(
        "png.yush",
        "world city\nmood dusk\nlights on\nsay \"City lights\"\n",
    );
    let out_png = std::env::temp_dir().join(format!("yush-cli-frame-{}.png", std::process::id()));
    let out = yush(&[
        "frame",
        &p,
        "--t",
        "3",
        "-o",
        out_png.to_str().unwrap(),
        "--width",
        "216",
    ]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let bytes = std::fs::read(&out_png).unwrap();
    assert_eq!(&bytes[1..4], b"PNG");
    // Width and height from the IHDR chunk.
    let w = u32::from_be_bytes(bytes[16..20].try_into().unwrap());
    let h = u32::from_be_bytes(bytes[20..24].try_into().unwrap());
    assert_eq!((w, h), (216, 384));
}

#[test]
fn render_explains_bad_options() {
    let p = script("render.yush", "mood day\nsay \"Hi\"\n");
    let cases: [(&[&str], &str); 4] = [
        (
            &["render", &p],
            "yush render needs an output file, like: yush render story.yush -o story.mp4.",
        ),
        (
            &["render", &p, "-o", "x.mp4", "--fps", "24"],
            "--fps takes 30 or 60, not \"24\".",
        ),
        (
            &["render", &p, "-o", "x.mp4", "--width", "0"],
            "--width takes an even number of pixels from 16 to 4320, not \"0\".",
        ),
        (
            &["render", "-o", "x.mp4"],
            "yush render needs a script file, like: yush render story.yush -o story.mp4.",
        ),
    ];
    for (args, want) in cases {
        let out = yush(args);
        assert!(!out.status.success(), "{args:?}");
        let stderr = String::from_utf8(out.stderr).unwrap();
        assert!(stderr.contains(want), "{args:?}: {stderr}");
    }
}
