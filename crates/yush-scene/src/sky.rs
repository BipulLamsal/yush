//! The shared sky: paper bands, stars, moon, sun and clouds.

use crate::color::{Palette, WHITE, css, mix};
use crate::draw::{FillRule, Painter};
use crate::path::{Path, cut, disc};
use crate::rng::Rng;
use crate::{HEIGHT, WIDTH, lerp};
use std::f64::consts::{PI, TAU};
use std::sync::Arc;

pub struct Star {
    x: f64,
    y: f64,
    r: f64,
    p: f64,
}

pub struct Cloud {
    x: f64,
    y: f64,
    s: f64,
    v: f64,
}

pub struct Sky {
    pub horizon: f64,
    bands: Vec<Arc<Path>>,
    stars: Vec<Star>,
    clouds: Vec<Cloud>,
}

impl Sky {
    pub fn new(r: &mut Rng, horizon: f64) -> Self {
        let bands = (1..=5)
            .map(|k| {
                let kf = k as f64;
                let y = horizon - kf * horizon / 6.2;
                let mut pts = vec![[-300.0, -200.0], [1380.0, -200.0]];
                let mut x = 1380.0;
                while x >= -300.0 {
                    pts.push([
                        x,
                        y + 14.0 * (x * 0.004 + kf * 1.7).sin() + 8.0 * (x * 0.011 + kf).sin(),
                    ]);
                    x -= 60.0;
                }
                Arc::new(cut(&pts, k * 13, 2.0))
            })
            .collect();
        let stars = (0..70)
            .map(|_| {
                let x = r.next() * 1300.0 - 110.0;
                let y = r.next() * horizon * 0.8;
                let rr = r.next() * 7.0 + 4.0;
                let p = r.next() * 6.0;
                Star { x, y, r: rr, p }
            })
            .collect();
        let clouds = [
            (120.0, 330.0, 1.05, 9.0),
            (760.0, 200.0, 0.8, 6.0),
            (520.0, 600.0, 1.25, 12.0),
            (-200.0, 860.0, 0.9, 8.0),
            (980.0, 960.0, 1.0, 10.0),
        ]
        .into_iter()
        .filter(|c| c.1 < horizon - 120.0)
        .map(|(x, y, s, v)| Cloud { x, y, s, v })
        .collect();
        Sky {
            horizon,
            bands,
            stars,
            clouds,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &self,
        g: &mut Painter,
        p: &Palette,
        t: f64,
        z: f64,
        cam_x: f64,
        sun_x: f64,
        sun_pos: f64,
    ) {
        g.fill_rect(-10.0, -10.0, WIDTH + 20.0, HEIGHT + 20.0, css(p.sky_b, 1.0));
        for (i, b) in self.bands.iter().enumerate() {
            g.fill_lv(b, css(mix(p.sky_b, p.sky_a, (i + 1) as f64 / 5.0), 1.0), 1);
        }
        if p.stars > 0.02 {
            g.layer(0.05, z, cam_x, |g| {
                g.shadow(0);
                for s in &self.stars {
                    let tw = 0.55 + 0.45 * (t * 2.1 + s.p).sin();
                    g.set_alpha(p.stars * tw);
                    let r = s.r * (0.7 + 0.3 * tw);
                    let k = r * 0.28;
                    let mut path = Path::new();
                    path.move_to(s.x, s.y - r)
                        .line_to(s.x + k, s.y - k)
                        .line_to(s.x + r, s.y)
                        .line_to(s.x + k, s.y + k)
                        .line_to(s.x, s.y + r)
                        .line_to(s.x - k, s.y + k)
                        .line_to(s.x - r, s.y)
                        .line_to(s.x - k, s.y - k)
                        .close();
                    g.fill_new(path, css(p.ink, 1.0), 0);
                }
                g.set_alpha(1.0);
            });
        }
        if p.moon > 0.02 {
            g.layer(0.08, z, cam_x, |g| {
                g.set_alpha(p.moon);
                g.fill_new(disc(830.0, 250.0, 120.0), css(p.ink, 0.08), 0);
                g.fill_new(disc(830.0, 250.0, 84.0), css(p.ink, 0.1), 0);
                g.save();
                let mut cl = Path::new();
                cl.rect(0.0, 0.0, WIDTH, HEIGHT);
                cl.arc(858.0, 232.0, 46.0, 0.0, TAU, false);
                g.clip(cl, FillRule::EvenOdd);
                g.fill_new(
                    disc(830.0, 250.0, 54.0),
                    css(mix(p.ink, p.sky_b, 0.1), 1.0),
                    1,
                );
                g.restore();
                g.set_alpha(1.0);
            });
        }
        if sun_pos > 0.001 {
            g.layer(0.1, z, cam_x, |g| {
                let sy = lerp(self.horizon + 160.0, 260.0, sun_pos);
                g.fill_new(disc(sun_x, sy, 170.0), css(p.sun, 0.16), 0);
                g.fill_new(disc(sun_x, sy, 124.0), css(p.sun, 0.24), 0);
                g.fill_new(disc(sun_x, sy, 84.0), css(p.sun, 1.0), 2);
            });
        }
        g.layer(0.2, z, cam_x, |g| {
            let cc = css(mix(p.sky_b, WHITE, 0.4), 1.0);
            for c in &self.clouds {
                g.fill_new(cloud_path(c, t), cc, 1);
            }
        });
    }
}

fn cloud_path(c: &Cloud, t: f64) -> Path {
    let x = ((c.x + t * c.v) % 1500.0 + 1500.0) % 1500.0 - 250.0;
    let (y, s) = (c.y, c.s);
    let mut p = Path::new();
    p.move_to(x - 60.0 * s, y);
    p.arc(x, y, 52.0 * s, PI, PI * 1.95, false);
    p.arc(
        x + 66.0 * s,
        y - 30.0 * s,
        64.0 * s,
        PI * 1.15,
        PI * 1.9,
        false,
    );
    p.arc(x + 140.0 * s, y - 4.0 * s, 46.0 * s, PI * 1.25, 0.0, false);
    p.line_to(x + 186.0 * s, y + 16.0 * s);
    p.line_to(x - 60.0 * s, y + 16.0 * s);
    p.close();
    p
}
