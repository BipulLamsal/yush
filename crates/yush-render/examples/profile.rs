//! Where does frame time go? cargo run --release -p yush-render --example profile <story.yush>
use std::time::Instant;
use yush_scene::{FrameOptions, Op, Scene};

fn main() {
    let path = std::env::args().nth(1).expect("story path");
    let src = std::fs::read_to_string(path).unwrap();
    let scene = Scene::new(yush_timeline::compile(&yush_script::parse(&src).unwrap()));
    let mut r = yush_render::Renderer::new().unwrap();
    let n = 120;
    let ts: Vec<f64> = (0..n)
        .map(|i| i as f64 * scene.timeline().duration / n as f64)
        .collect();
    let t0 = Instant::now();
    let lists: Vec<_> = ts
        .iter()
        .map(|&t| scene.frame(t, FrameOptions::default()))
        .collect();
    let scene_ms = t0.elapsed().as_secs_f64() * 1000.0 / n as f64;
    let shadows: usize = lists
        .iter()
        .map(|l| {
            l.ops
                .iter()
                .filter(|o| {
                    matches!(
                        o,
                        Op::Fill {
                            shadow: Some(_),
                            ..
                        }
                    )
                })
                .count()
        })
        .sum::<usize>()
        / n;
    let ops: usize = lists.iter().map(|l| l.ops.len()).sum::<usize>() / n;
    r.render(&lists[0], 1080, 1920);
    let t1 = Instant::now();
    for l in &lists {
        r.render(l, 1080, 1920);
    }
    let render_ms = t1.elapsed().as_secs_f64() * 1000.0 / n as f64;
    let plain: Vec<_> = lists
        .iter()
        .map(|l| {
            let mut l = l.clone();
            for o in &mut l.ops {
                if let Op::Fill { shadow, .. } = o {
                    *shadow = None;
                }
            }
            l
        })
        .collect();
    let t2 = Instant::now();
    for l in &plain {
        r.render(l, 1080, 1920);
    }
    let plain_ms = t2.elapsed().as_secs_f64() * 1000.0 / n as f64;
    println!("without shadows: {plain_ms:.2} ms");
    println!(
        "{}: scene {scene_ms:.2} ms, render {render_ms:.2} ms per frame; {ops} ops, {shadows} shadowed",
        r.adapter()
    );
}
