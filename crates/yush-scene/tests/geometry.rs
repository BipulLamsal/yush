//! World geometry must match the prototype exactly: every light's position,
//! size and seeded values come out of the same random sequence as the rest
//! of the world, so this catches any drift in RNG call order.

use serde_json::Value;
use std::path::Path;
use yush_scene::Scene;

#[test]
fn lights_match_the_prototype() {
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/golden/prototype/lights.json");
    let proto: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    for world in ["valley", "city", "lake", "studio"] {
        let script = yush_script::parse(&format!("world {world}\nmood night")).unwrap();
        let scene = Scene::new(yush_timeline::compile(&script));
        let want = proto[world].as_array().unwrap();
        let got = scene.lights();
        assert_eq!(got.len(), want.len(), "{world}: light count");
        for (g, w) in got.iter().zip(want) {
            let num = |k: &str| w[k].as_f64().unwrap();
            for (name, a, b) in [
                ("x", g.x, num("x")),
                ("y", g.y, num("y")),
                ("w", g.w, num("w")),
                ("h", g.h, num("h")),
                ("r", g.r, num("r")),
                ("f", g.f, num("f")),
            ] {
                assert!(
                    (a - b).abs() < 1e-9,
                    "{world} light {}: {name} = {a}, prototype {b}",
                    g.i
                );
            }
            assert_eq!(g.bulb, w["kind"] == "bulb", "{world} light {}", g.i);
        }
    }
}

/// With the window clicks added, a story's cues match the prototype's full
/// cue list (time within 1 ms, same kind and parameter).
#[test]
fn cues_match_the_prototype() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for name in [
        "hackathon",
        "lake-festival",
        "tea-shop",
        "app-launch",
        "base-camp-trek",
    ] {
        let src = std::fs::read_to_string(root.join(format!("tests/scripts/{name}.yush"))).unwrap();
        let scene = Scene::new(yush_timeline::compile(&yush_script::parse(&src).unwrap()));
        let proto: Value = serde_json::from_str(
            &std::fs::read_to_string(
                root.join(format!("tests/golden/prototype/{name}/timeline.json")),
            )
            .unwrap(),
        )
        .unwrap();
        let want = proto["cues"].as_array().unwrap();
        let got = scene.cues();
        assert_eq!(got.len(), want.len(), "{name}: cue count");
        for (g, w) in got.iter().zip(want) {
            let kind = serde_json::to_value(g.kind).unwrap();
            assert_eq!(kind, w["k"], "{name}: cue at {}", g.t);
            assert!(
                (g.t - w["t"].as_f64().unwrap()).abs() < 1e-3,
                "{name}: {kind} at {} vs {}",
                g.t,
                w["t"]
            );
            if let (Some(p), Some(wp)) = (g.param, w["p"].as_f64()) {
                assert!(
                    (p - wp).abs() < 1e-9,
                    "{name}: {kind} at {} param {p} vs {wp}",
                    g.t
                );
            }
        }
    }
}

/// Each `lights on` click sounds as a window starts to light: dark just
/// before the click, lit within one frame (1/30 s) after it.
#[test]
fn clicks_land_on_window_switches() {
    let script = yush_script::parse("world city\nmood night\nwait 1\nlights on\nwait 2").unwrap();
    let scene = Scene::new(yush_timeline::compile(&script));
    let tl = scene.timeline();
    let st = yush_scene::State { tl };
    let clicks: Vec<f64> = scene
        .cues()
        .iter()
        .filter(|c| c.kind == yush_timeline::CueKind::Click)
        .map(|c| c.t)
        .collect();
    assert!(clicks.len() >= 10, "{} clicks", clicks.len());
    for t in clicks {
        let ok = scene
            .lights()
            .iter()
            .any(|w| st.light(w, t - 1e-6) == 0.0 && st.light(w, t + 1.0 / 30.0) > 0.0);
        assert!(ok, "no window starts lighting at the click at {t:.3} s");
    }
}
