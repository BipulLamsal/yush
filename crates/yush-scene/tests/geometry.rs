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
