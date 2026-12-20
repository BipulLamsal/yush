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
            .starts_with("unknown command \"dance\". Commands: check, timeline.")
    );
    assert!(yush(&[]).status.success());
}
