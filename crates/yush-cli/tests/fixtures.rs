//! Fixture checks: the test scripts cover the whole v0 language, and every
//! script has prototype golden frames (PNG at half size, 540x960, with and without text,
//! at least 6 times) and a
//! golden timeline. Regenerate goldens with `node tools/golden/capture.mjs`.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

const MIN_FRAMES: usize = 6;

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn test_scripts() -> Vec<PathBuf> {
    let mut v: Vec<_> = fs::read_dir(repo_root().join("tests/scripts"))
        .expect("tests/scripts exists")
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "yush"))
        .collect();
    v.sort();
    v
}

/// Unquoted words of each command line, lowercased (comments and blanks skipped).
fn command_lines(src: &str) -> Vec<Vec<String>> {
    src.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with("//"))
        .map(|l| {
            l.split('"')
                .step_by(2)
                .flat_map(str::split_whitespace)
                .map(str::to_lowercase)
                .collect()
        })
        .collect()
}

#[test]
fn scripts_cover_every_command_and_argument() {
    let mut seen = BTreeSet::new();
    for path in test_scripts() {
        for words in command_lines(&fs::read_to_string(&path).unwrap()) {
            let cmd = words[0].clone();
            seen.insert(cmd.clone());
            match cmd.as_str() {
                "world" | "mood" | "lights" | "sun" | "camera" => {
                    seen.insert(format!("{cmd} {}", words[1]));
                }
                // count FROM TO "label" vs count TO "label"
                "count" => {
                    seen.insert(format!("count {} numbers", words.len() - 1));
                }
                _ => {}
            }
        }
    }
    let required = [
        "mood",
        "say",
        "count",
        "lights",
        "sun",
        "camera",
        "wait",
        "mood night",
        "mood dawn",
        "mood dusk",
        "mood day",
        "mood sunset",
        "lights on",
        "lights off",
        "lights flicker",
        "sun rise",
        "sun set",
        "camera push",
        "camera pull",
        "count 1 numbers",
        "count 2 numbers",
    ];
    let missing: Vec<_> = required.iter().filter(|r| !seen.contains(**r)).collect();
    assert!(missing.is_empty(), "test scripts never use: {missing:?}");
}

fn png_size(path: &Path) -> (u32, u32) {
    let b = fs::read(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    assert_eq!(
        &b[..8],
        b"\x89PNG\r\n\x1a\n",
        "{} is not a PNG",
        path.display()
    );
    let be = |i: usize| u32::from_be_bytes(b[i..i + 4].try_into().unwrap());
    (be(16), be(20))
}

#[test]
fn every_script_has_prototype_goldens() {
    let dir = repo_root().join("tests/golden/prototype");
    let manifest: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(dir.join("manifest.json")).unwrap()).unwrap();
    let entries = manifest["scripts"].as_array().unwrap();

    for script in test_scripts() {
        let name = script.file_stem().unwrap().to_str().unwrap();
        let entry = entries
            .iter()
            .find(|e| e["name"] == name)
            .unwrap_or_else(|| panic!("{name}: no goldens; run node tools/golden/capture.mjs"));
        let frames = entry["frames"].as_array().unwrap();
        assert!(
            frames.len() >= MIN_FRAMES,
            "{name}: only {} frames",
            frames.len()
        );
        for f in frames {
            for variant in ["full", "scene"] {
                let png = dir.join(f[variant].as_str().unwrap());
                assert_eq!(png_size(&png), (540, 960), "{}", png.display());
            }
        }
        let tl = dir.join(entry["timeline"].as_str().unwrap());
        let tl: serde_json::Value = serde_json::from_str(&fs::read_to_string(tl).unwrap()).unwrap();
        assert_eq!(
            tl["TOT"], entry["duration"],
            "{name}: timeline/manifest duration mismatch"
        );
    }
}
