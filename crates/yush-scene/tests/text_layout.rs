//! Text layout must match the prototype's: same font size after shrinking,
//! same line breaks, and every word at the same place and width. The
//! prototype's layout is saved in each script's golden `timeline.json`.

use serde_json::Value;
use std::path::Path;
use yush_scene::Scene;
use yush_scene::text::Block;

fn check(name: &str, block: &Block, want: &Value) {
    let close = |a: f64, b: &Value, what: &str| {
        let b = b.as_f64().unwrap();
        assert!((a - b).abs() < 1e-3, "{name}: {what} = {a}, prototype {b}");
    };
    close(block.size, &want["size"], "size");
    close(block.lh, &want["lh"], "line height");
    assert_eq!(
        block.lines as u64,
        want["lines"].as_u64().unwrap(),
        "{name}: lines"
    );
    let pos = want["pos"].as_array().unwrap();
    assert_eq!(block.words.len(), pos.len(), "{name}: words");
    for (w, p) in block.words.iter().zip(pos) {
        let label = format!("word \"{}\"", w.word);
        assert_eq!(w.word, p["w"].as_str().unwrap(), "{name}");
        assert_eq!(
            w.line as u64,
            p["line"].as_u64().unwrap(),
            "{name}: {label} line"
        );
        close(w.ww, &p["ww"], &format!("{label} width"));
        close(w.w75, &p["w75"], &format!("{label} condensed width"));
        close(w.x, &p["x"], &format!("{label} x"));
        close(w.y, &p["y"], &format!("{label} y"));
    }
}

#[test]
fn layout_matches_the_prototype() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut blocks = 0;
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
        let texts = scene.texts();
        let (mut says, mut counts) = (texts.says.iter(), texts.counts.iter());
        for e in proto["texts"].as_array().unwrap() {
            if e["k"] == "say" {
                check(name, says.next().unwrap(), e);
                blocks += 1;
            } else {
                let c = counts.next().unwrap();
                match (&c.label, e.get("lab")) {
                    (Some(l), Some(want)) => {
                        check(name, l, want);
                        blocks += 1;
                    }
                    (None, None) => {}
                    _ => panic!("{name}: count label differs from the prototype"),
                }
            }
        }
    }
    assert!(blocks > 20, "only {blocks} blocks checked");
}

#[test]
fn long_lines_shrink_to_fit() {
    let words = "Seventeen kilometres of switchbacks and suspension bridges before the tea house";
    let script = yush_script::parse(&format!("mood day\nsay \"{words}\"")).unwrap();
    let scene = Scene::new(yush_timeline::compile(&script));
    let b = &scene.texts().says[0];
    assert!(b.size < 210.0, "size {}", b.size);
    assert!(
        b.lines as f64 * b.lh <= 660.0,
        "block is {} px tall",
        b.lines as f64 * b.lh
    );
    for w in &b.words {
        assert!(
            w.x + w.ww <= 80.0 + 920.0 + 1e-9,
            "\"{}\" ends at {}",
            w.word,
            w.x + w.ww
        );
    }
}
