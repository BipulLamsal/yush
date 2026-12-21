//! The mix must sound like the prototype's: its 10 ms loudness envelope is
//! compared with the one Chromium renders from the prototype's own Web
//! Audio graphs (`tests/golden/prototype/<story>/audio.json`). Noise is
//! seeded differently on each side, so the check is on envelopes, not
//! samples.

use serde_json::Value;
use std::path::Path;
use yush_scene::Scene;

pub struct Stats {
    pub corr: f64,
    pub median_db: f64,
    pub p90_db: f64,
    pub energy_ratio: f64,
}

fn db(x: f64) -> f64 {
    20.0 * x.max(1e-5).log10()
}

fn compare(ours: &[f64], proto: &[f64]) -> Stats {
    let n = ours.len().min(proto.len());
    let (a, b) = (&ours[..n], &proto[..n]);
    let mean = |v: &[f64]| v.iter().sum::<f64>() / v.len() as f64;
    let (ma, mb) = (mean(a), mean(b));
    let cov: f64 = a.iter().zip(b).map(|(x, y)| (x - ma) * (y - mb)).sum();
    let va: f64 = a.iter().map(|x| (x - ma).powi(2)).sum();
    let vb: f64 = b.iter().map(|y| (y - mb).powi(2)).sum();
    let mut d: Vec<f64> = a
        .iter()
        .zip(b)
        .filter(|(_, y)| **y > 0.003)
        .map(|(x, y)| (db(*x) - db(*y)).abs())
        .collect();
    d.sort_by(f64::total_cmp);
    let energy = |v: &[f64]| v.iter().map(|x| x * x).sum::<f64>();
    Stats {
        corr: cov / (va * vb).sqrt(),
        median_db: d[d.len() / 2],
        p90_db: d[d.len() * 9 / 10],
        energy_ratio: energy(a) / energy(b),
    }
}

#[test]
fn mix_matches_prototype_envelopes() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut failures = Vec::new();
    for name in [
        "hackathon",
        "lake-festival",
        "tea-shop",
        "app-launch",
        "base-camp-trek",
    ] {
        let src = std::fs::read_to_string(root.join(format!("tests/scripts/{name}.yush"))).unwrap();
        let scene = Scene::new(yush_timeline::compile(&yush_script::parse(&src).unwrap()));
        let tl = scene.timeline();
        let samples = yush_audio::mix(&scene.cues(), tl.duration);
        let proto: Value = serde_json::from_str(
            &std::fs::read_to_string(
                root.join(format!("tests/golden/prototype/{name}/audio.json")),
            )
            .unwrap(),
        )
        .unwrap();
        let want: Vec<f64> = proto["rms"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_f64().unwrap())
            .collect();
        let ours = yush_audio::envelope(&samples, 0.01);
        // The last 0.6 s are left out: our mix ends with a 20 ms fade.
        let keep = want.len().saturating_sub(60);
        let s = compare(&ours[..keep], &want[..keep]);
        if std::env::var("YUSH_AUDIO_DUMP").is_ok_and(|v| v == name) {
            for (i, (a, b)) in ours.iter().zip(&want).enumerate() {
                println!("{:.2} {a:.5} {b:.5}", i as f64 / 100.0);
            }
        }
        eprintln!(
            "{name}: envelope correlation {:.4}, median level difference {:.2} dB, 90th percentile {:.2} dB, energy ratio {:.3}",
            s.corr, s.median_db, s.p90_db, s.energy_ratio
        );
        // Clean mixes (no drone): correlation 0.976-0.9987 (the flicker buzz
        // is random on both sides, and with no drone under it its silent
        // gaps no longer line up), median 0.22-0.36 dB, 90th percentile up to
        // 2.2 dB (quiet decay tails), energy within 0-2.4%.
        if s.corr < 0.965
            || s.median_db > 0.5
            || s.p90_db > 2.5
            || !(0.98..1.025).contains(&s.energy_ratio)
        {
            failures.push(format!(
                "{name}: correlation {:.4} (want >= 0.965), median {:.2} dB (want <= 0.5), 90th percentile {:.2} dB (want <= 2.5), energy ratio {:.3} (want 0.98-1.025)",
                s.corr, s.median_db, s.p90_db, s.energy_ratio
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
