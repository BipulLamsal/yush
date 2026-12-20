//! Rendered scenes must match the prototype's `scene` goldens (no text, no
//! grain) at the goldens' 540x960 size: SSIM on luma, plus the share of
//! pixels that differ (see the limits below).
//!
//! Needs a GPU adapter. On machines without one, install a software Vulkan
//! driver (Mesa lavapipe) or set WGPU_BACKEND=gl.

use serde_json::Value;
use std::path::{Path, PathBuf};
use std::time::Instant;
use yush_render::Renderer;
use yush_scene::{FrameOptions, Scene};

/// Frames match at ~0.997; 0.98 leaves room for driver differences while
/// still catching a moved shape or a wrong colour.
const MIN_SSIM: f64 = 0.98;
/// SSIM misses soft changes like a shadow drawn 6 px off, so the share of
/// pixels that differ is checked too. Clean renders: at most 0.9% of pixels
/// off by more than 8 levels (mean 0.5%), 1.6% off by more than 4 on
/// average. A shadow offset of 8 -> 20 px gives up to 3.3% and 4.7%.
const MAX_OFF8: f64 = 0.015;
const MAX_MEAN_OFF4: f64 = 0.025;
/// With text, Chromium's glyph anti-aliasing differs from ours by a 1 px
/// rim around every letter (positions match to 0.001 px; see the scene
/// crate's layout test). Clean renders: up to 1.84% off by more than 8,
/// 2.26% off by more than 4 on average.
const MAX_OFF8_TEXT: f64 = 0.025;
const MAX_MEAN_OFF4_TEXT: f64 = 0.03;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read_png(path: &Path) -> (u32, u32, Vec<u8>) {
    let dec = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(path).unwrap()));
    let mut r = dec.read_info().unwrap();
    let mut buf = vec![0; r.output_buffer_size().unwrap()];
    let info = r.next_frame(&mut buf).unwrap();
    let ch = info.color_type.samples();
    let rgba = buf[..info.buffer_size()]
        .chunks(ch)
        .flat_map(|p| [p[0], p[1], p[2], 255])
        .collect();
    (info.width, info.height, rgba)
}

fn luma(rgba: &[u8]) -> Vec<f64> {
    rgba.chunks(4)
        .map(|p| 0.299 * p[0] as f64 + 0.587 * p[1] as f64 + 0.114 * p[2] as f64)
        .collect()
}

/// Mean SSIM over 8x8 windows with stride 4.
fn ssim(a: &[f64], b: &[f64], w: usize, h: usize) -> f64 {
    let (c1, c2) = ((0.01f64 * 255.0).powi(2), (0.03f64 * 255.0).powi(2));
    let (mut sum, mut n) = (0.0, 0);
    for y in (0..h - 8).step_by(4) {
        for x in (0..w - 8).step_by(4) {
            let (mut ma, mut mb) = (0.0, 0.0);
            for j in 0..8 {
                for i in 0..8 {
                    ma += a[(y + j) * w + x + i];
                    mb += b[(y + j) * w + x + i];
                }
            }
            ma /= 64.0;
            mb /= 64.0;
            let (mut va, mut vb, mut cov) = (0.0, 0.0, 0.0);
            for j in 0..8 {
                for i in 0..8 {
                    let (da, db) = (a[(y + j) * w + x + i] - ma, b[(y + j) * w + x + i] - mb);
                    va += da * da;
                    vb += db * db;
                    cov += da * db;
                }
            }
            let (va, vb, cov) = (va / 63.0, vb / 63.0, cov / 63.0);
            sum += ((2.0 * ma * mb + c1) * (2.0 * cov + c2))
                / ((ma * ma + mb * mb + c1) * (va + vb + c2));
            n += 1;
        }
    }
    sum / n as f64
}

/// Mean absolute difference per channel (0-255), RGB only.
fn mean_abs_diff(a: &[u8], b: &[u8]) -> f64 {
    let (mut sum, mut n) = (0u64, 0u64);
    for (pa, pb) in a.chunks(4).zip(b.chunks(4)) {
        for c in 0..3 {
            sum += (pa[c] as i32 - pb[c] as i32).unsigned_abs() as u64;
            n += 1;
        }
    }
    sum as f64 / n as f64
}

/// Share of pixels where some channel differs by more than `tol`.
fn share_off(a: &[u8], b: &[u8], tol: i32) -> f64 {
    let n = a.len() / 4;
    let off = a
        .chunks(4)
        .zip(b.chunks(4))
        .filter(|(pa, pb)| (0..3).any(|c| (pa[c] as i32 - pb[c] as i32).abs() > tol))
        .count();
    off as f64 / n as f64
}

fn scene_for(script: &str) -> Scene {
    let src = std::fs::read_to_string(root().join(script)).unwrap();
    Scene::new(yush_timeline::compile(&yush_script::parse(&src).unwrap()))
}

#[test]
fn scenes_match_prototype_goldens() {
    compare_goldens("scene", false, MAX_OFF8, MAX_MEAN_OFF4);
}

#[test]
fn frames_with_text_match_prototype_goldens() {
    compare_goldens("full", true, MAX_OFF8_TEXT, MAX_MEAN_OFF4_TEXT);
}

/// Compares every golden of one variant (`scene` or `full`).
fn compare_goldens(variant: &str, text: bool, max_off8: f64, max_mean_off4: f64) {
    let mut r = Renderer::new().expect("GPU adapter");
    eprintln!("adapter: {}", r.adapter());
    let gdir = root().join("tests/golden/prototype");
    let manifest: Value =
        serde_json::from_str(&std::fs::read_to_string(gdir.join("manifest.json")).unwrap())
            .unwrap();
    let opts = FrameOptions { text, grain: false };
    let mut failures = Vec::new();
    let mut worst = (1.0, String::new());
    let (mut off4_sum, mut n) = (0.0, 0);
    for s in manifest["scripts"].as_array().unwrap() {
        let scene = scene_for(s["script"].as_str().unwrap());
        for f in s["frames"].as_array().unwrap() {
            let t = f["t"].as_f64().unwrap();
            let (w, h, want) = read_png(&gdir.join(f[variant].as_str().unwrap()));
            let got = r.render(&scene.frame(t, opts), w, h);
            let v = ssim(&luma(&got), &luma(&want), w as usize, h as usize);
            let (off4, off8) = (share_off(&got, &want, 4), share_off(&got, &want, 8));
            off4_sum += off4;
            n += 1;
            let name = format!("{variant} {} t={t}", s["name"].as_str().unwrap());
            if std::env::var("YUSH_GOLDEN_STATS").is_ok() {
                eprintln!(
                    "{name}: SSIM {v:.4}, off4 {off4:.4}, off8 {off8:.4}, mean diff {:.3}",
                    mean_abs_diff(&got, &want)
                );
            }
            if off8 > max_off8 {
                failures.push(format!(
                    "{name}: {:.2}% of pixels off by more than 8 (limit {:.1}%)",
                    off8 * 100.0,
                    max_off8 * 100.0
                ));
            }
            if v < worst.0 {
                worst = (v, name.clone());
            }
            if v < MIN_SSIM {
                failures.push(format!("{name}: SSIM {v:.4}"));
            }
        }
    }
    let mean_off4 = off4_sum / n as f64;
    eprintln!(
        "worst SSIM {:.4} at {}; mean off4 {mean_off4:.4}",
        worst.0, worst.1
    );
    if mean_off4 > max_mean_off4 {
        failures.push(format!(
            "on average {:.2}% of pixels off by more than 4 (limit {:.1}%)",
            mean_off4 * 100.0,
            max_mean_off4 * 100.0
        ));
    }
    assert!(
        failures.is_empty(),
        "frames below SSIM {MIN_SSIM}:\n{}",
        failures.join("\n")
    );
}

/// 2x2 box downscale, like the capture's half-size drawImage.
fn half(rgba: &[u8], w: usize, h: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(w * h);
    for y in 0..h / 2 {
        for x in 0..w / 2 {
            for c in 0..4 {
                let px =
                    |dx: usize, dy: usize| rgba[((2 * y + dy) * w + 2 * x + dx) * 4 + c] as u32;
                out.push(((px(0, 0) + px(1, 0) + px(0, 1) + px(1, 1) + 2) / 4) as u8);
            }
        }
    }
    out
}

#[test]
fn grain_matches_prototype() {
    let mut r = Renderer::new().expect("GPU adapter");
    let gdir = root().join("tests/golden/prototype");
    let manifest: Value =
        serde_json::from_str(&std::fs::read_to_string(gdir.join("manifest.json")).unwrap())
            .unwrap();
    let s = manifest["scripts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s.get("grain").is_some())
        .expect("a grain golden");
    let g = &s["grain"];
    let scene = scene_for(s["script"].as_str().unwrap());
    let (w, h, want) = read_png(&gdir.join(g["file"].as_str().unwrap()));
    // The grain tile is in canvas pixels, so render full size and halve.
    let full = r.render(
        &scene.frame(
            g["t"].as_f64().unwrap(),
            FrameOptions {
                text: false,
                grain: true,
            },
        ),
        w * 2,
        h * 2,
    );
    let got = half(&full, w as usize * 2, h as usize * 2);
    let v = ssim(&luma(&got), &luma(&want), w as usize, h as usize);
    eprintln!("grain SSIM {v:.4}");
    assert!(v >= MIN_SSIM, "grain frame SSIM {v:.4}, want >= {MIN_SSIM}");
}

#[test]
fn renders_are_deterministic() {
    let mut r = Renderer::new().expect("GPU adapter");
    let scene = scene_for("tests/scripts/lake-festival.yush");
    let list = scene.frame(7.3, FrameOptions::default());
    assert_eq!(r.render(&list, 270, 480), r.render(&list, 270, 480));
}

/// Full-size frames should render in under 50 ms on a real GPU. Software
/// rasterizers (lavapipe, llvmpipe) are much slower, so the budget is only
/// enforced when YUSH_PERF=1.
#[test]
fn full_size_frame_time() {
    let mut r = Renderer::new().expect("GPU adapter");
    let scene = scene_for("tests/scripts/tea-shop.yush");
    r.render(&scene.frame(0.0, FrameOptions::default()), 1080, 1920);
    let n = 10;
    let start = Instant::now();
    for i in 0..n {
        let list = scene.frame(4.0 + i as f64 * 0.4, FrameOptions::default());
        r.render(&list, 1080, 1920);
    }
    let ms = start.elapsed().as_secs_f64() * 1000.0 / n as f64;
    eprintln!(
        "{}: {ms:.1} ms per 1080x1920 frame (scene + render + readback)",
        r.adapter()
    );
    if std::env::var("YUSH_PERF").is_ok_and(|v| v == "1") {
        assert!(ms < 50.0, "{ms:.1} ms per frame, budget 50 ms");
    }
}
