//! Timelines must match the reference prototype within 1 ms, and must not
//! drift from the committed Rust goldens in `tests/golden/timeline/`.
//! Regenerate those on purpose with `UPDATE_GOLDEN=1 cargo test -p yush-timeline`.

use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use yush_timeline::{TextBlock, compile};

const TOLERANCE: f64 = 0.001;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn scripts() -> Vec<(String, String)> {
    let mut v: Vec<_> = fs::read_dir(root().join("tests/scripts"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "yush"))
        .map(|p| {
            let name = p.file_stem().unwrap().to_string_lossy().into_owned();
            (name, fs::read_to_string(&p).unwrap())
        })
        .collect();
    v.sort();
    assert!(!v.is_empty());
    v
}

fn near(what: &str, got: f64, want: &Value) {
    let want = want
        .as_f64()
        .unwrap_or_else(|| panic!("{what}: prototype value {want} is not a number"));
    assert!(
        (got - want).abs() <= TOLERANCE,
        "{what}: got {got}, prototype {want}"
    );
}

#[test]
fn matches_the_prototype_within_1ms() {
    for (name, src) in scripts() {
        let tl = compile(&yush_script::parse(&src).unwrap());
        let proto: Value = serde_json::from_str(
            &fs::read_to_string(
                root().join(format!("tests/golden/prototype/{name}/timeline.json")),
            )
            .unwrap(),
        )
        .unwrap();
        let p = |k: &str| &proto[k];
        near(&format!("{name} duration"), tl.duration, p("TOT"));
        assert_eq!(tl.world.as_str(), p("world"), "{name} world");
        assert_eq!(tl.start_mood.as_str(), p("start"), "{name} start mood");

        let pm = p("moods").as_array().unwrap();
        assert_eq!(tl.moods.len(), pm.len(), "{name} moods");
        for (m, q) in tl.moods.iter().zip(pm) {
            assert_eq!(m.mood.as_str(), q["m"]);
            near(&format!("{name} mood t0"), m.t0, &q["t0"]);
            near(&format!("{name} mood len"), m.len, &q["len"]);
        }
        for (what, ours, theirs) in [
            (
                "lights",
                tl.lights
                    .iter()
                    .map(|x| (x.mode.as_str(), x.t0, x.len))
                    .collect::<Vec<_>>(),
                p("lights"),
            ),
            (
                "suns",
                tl.suns
                    .iter()
                    .map(|x| (x.motion.as_str(), x.t0, x.len))
                    .collect(),
                p("suns"),
            ),
            (
                "cameras",
                tl.cameras
                    .iter()
                    .map(|x| (x.motion.as_str(), x.t0, x.len))
                    .collect(),
                p("cams"),
            ),
        ] {
            let theirs = theirs.as_array().unwrap();
            assert_eq!(ours.len(), theirs.len(), "{name} {what}");
            for ((m, t0, len), q) in ours.iter().zip(theirs) {
                assert_eq!(*m, q["m"], "{name} {what}");
                near(&format!("{name} {what} t0"), *t0, &q["t0"]);
                near(&format!("{name} {what} len"), *len, &q["len"]);
            }
        }

        let pt = p("texts").as_array().unwrap();
        assert_eq!(tl.texts.len(), pt.len(), "{name} texts");
        for (b, q) in tl.texts.iter().zip(pt) {
            let end_ok = |t_end: &Option<f64>| match t_end {
                Some(e) => near(&format!("{name} text end"), *e, &q["tEnd"]),
                // The prototype marks "stays to the end" as duration + 5.
                None => near(
                    &format!("{name} last text end"),
                    tl.duration + 5.0,
                    &q["tEnd"],
                ),
            };
            match b {
                TextBlock::Say {
                    text,
                    words,
                    t0,
                    t_end,
                    ..
                } => {
                    assert_eq!(q["k"], "say");
                    assert_eq!(text, q["s"].as_str().unwrap());
                    let pw: Vec<&str> = q["words"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|w| w.as_str().unwrap())
                        .collect();
                    assert_eq!(words, &pw);
                    near(&format!("{name} say t0"), *t0, &q["t0"]);
                    end_ok(t_end);
                }
                TextBlock::Count {
                    from,
                    to,
                    label,
                    t0,
                    len,
                    t_end,
                    label_t0,
                    ..
                } => {
                    assert_eq!(q["k"], "count");
                    near("count from", *from, &q["a"]);
                    near("count to", *to, &q["b"]);
                    assert_eq!(label.as_deref().unwrap_or(""), q["label"].as_str().unwrap());
                    near(&format!("{name} count t0"), *t0, &q["t0"]);
                    near(&format!("{name} count len"), *len, &q["len"]);
                    end_ok(t_end);
                    match label_t0 {
                        Some(l) => near(&format!("{name} label t0"), *l, &q["lab"]["t0"]),
                        None => assert!(q["lab"].is_null()),
                    }
                }
            }
        }

        // Window clicks for `lights on/off` are scene-driven (see DECISIONS), so
        // they are left out of the comparison. Flicker clicks (pitch 1.2) stay.
        let pc: Vec<&Value> = p("cues")
            .as_array()
            .unwrap()
            .iter()
            .filter(|c| !(c["k"] == "click" && c["p"].as_f64() != Some(1.2)))
            .collect();
        let ours = serde_json::to_value(&tl.cues).unwrap();
        let ours = ours.as_array().unwrap();
        assert_eq!(ours.len(), pc.len(), "{name} cue count");
        for (i, (c, q)) in ours.iter().zip(pc).enumerate() {
            let what = format!("{name} cue {i} ({})", c["kind"]);
            assert_eq!(c["kind"], q["k"], "{what}");
            near(&what, c["t"].as_f64().unwrap(), &q["t"]);
            match (&c["param"], &c["mood"]) {
                (Value::Null, Value::Null) => {
                    assert!(q["p"].is_null(), "{what}: prototype has p {}", q["p"])
                }
                (Value::Null, mood) => assert_eq!(mood, &q["p"], "{what}"),
                (param, _) => near(&format!("{what} param"), param.as_f64().unwrap(), &q["p"]),
            }
        }
    }
}

#[test]
fn matches_committed_goldens() {
    let update = std::env::var_os("UPDATE_GOLDEN").is_some();
    for (name, src) in scripts() {
        let tl = compile(&yush_script::parse(&src).unwrap());
        let json = serde_json::to_string_pretty(&tl).unwrap() + "\n";
        let path = root().join(format!("tests/golden/timeline/{name}.json"));
        if update {
            fs::write(&path, &json).unwrap();
            continue;
        }
        let want = fs::read_to_string(&path).unwrap_or_else(|_| {
            panic!(
                "{} missing; run UPDATE_GOLDEN=1 cargo test -p yush-timeline",
                path.display()
            )
        });
        assert!(
            json == want,
            "{name}: timeline differs from {}. If the change is intended, regenerate with UPDATE_GOLDEN=1 and say why in the commit.",
            path.display()
        );
    }
}
