//! `world lake`: a Pokhara-style lake with reflections, boats and reeds.

use super::{Ctx, Range, add_win, draw_wins};
use crate::color::{BLACK, Role, css, mix};
use crate::draw::{FillRule, Painter};
use crate::path::{Path, cut, poly};
use crate::rng::Rng;
use crate::{Light, lerp, sky::Sky};
use std::f64::consts::TAU;
use std::sync::Arc;

const WL: f64 = 1390.0;

struct Boat {
    x: f64,
    y: f64,
    role: Role,
    ph: f64,
    hull: Arc<Path>,
}

struct Reed {
    x: f64,
    y: f64,
    a: f64,
    ph: f64,
    blade: Arc<Path>,
}

pub struct Lake {
    pub wins: Vec<Light>,
    sky: Sky,
    peaks: Range,
    hill_l: Arc<Path>,
    hill_r: Arc<Path>,
    trees: Arc<Path>,
    houses: Arc<Path>,
    boats: Vec<Boat>,
    reeds: Vec<Reed>,
}

impl Lake {
    pub fn new() -> Self {
        let mut r = Rng::new(27);
        let mut wins = Vec::new();
        let sky = Sky::new(&mut r, 1240.0);
        let peak_pts = [
            [-320.0, 1080.0],
            [-120.0, 860.0],
            [60.0, 1010.0],
            [250.0, 780.0],
            [430.0, 900.0],
            [560.0, 560.0],
            [600.0, 640.0],
            [640.0, 520.0],
            [760.0, 860.0],
            [900.0, 760.0],
            [1060.0, 940.0],
            [1220.0, 820.0],
            [1400.0, 1000.0],
        ];
        let peaks = Range::new(&peak_pts, 1240.0, 301, 0.26, 150.0);
        let hill_l = Arc::new(cut(
            &[
                [-320.0, WL + 4.0],
                [-320.0, 1120.0],
                [-120.0, 1100.0],
                [120.0, 1210.0],
                [330.0, 1330.0],
                [470.0, WL + 4.0],
            ],
            311,
            2.0,
        ));
        let hill_r = Arc::new(cut(
            &[
                [620.0, WL + 4.0],
                [780.0, 1320.0],
                [960.0, 1220.0],
                [1160.0, 1180.0],
                [1400.0, 1230.0],
                [1400.0, WL + 4.0],
            ],
            313,
            2.0,
        ));
        let mut trees = Path::new();
        {
            let mut r2 = Rng::new(71);
            for _ in 0..60 {
                let left = r2.next() < 0.55;
                let x = if left {
                    -300.0 + r2.next() * 740.0
                } else {
                    640.0 + r2.next() * 740.0
                };
                let y = if left {
                    if x < 120.0 {
                        lerp(1100.0, 1210.0, (x + 300.0) / 420.0)
                    } else {
                        lerp(1210.0, 1390.0, (x - 120.0) / 350.0)
                    }
                } else if x < 960.0 {
                    lerp(1390.0, 1220.0, (x - 620.0) / 340.0)
                } else {
                    1210.0
                };
                let rx = 10.0 + r2.next() * 8.0;
                let ry = 14.0 + r2.next() * 8.0;
                let mut e = Path::new();
                e.ellipse(x, y + 14.0, rx, ry, 0.0, 0.0, TAU, false);
                trees.add(&e);
            }
        }
        let mut houses = Path::new();
        for (i, &(x, w, h)) in [
            (40.0, 90.0, 110.0),
            (150.0, 70.0, 80.0),
            (230.0, 100.0, 130.0),
            (350.0, 80.0, 90.0),
        ]
        .iter()
        .enumerate()
        {
            houses.add(&cut(
                &[
                    [x, WL + 6.0],
                    [x, WL - h],
                    [x + w, WL - h],
                    [x + w, WL + 6.0],
                ],
                330 + i as i64,
                1.1,
            ));
            houses.add(&poly(&[
                [x - 10.0, WL - h + 4.0],
                [x + w / 2.0, WL - h - 36.0],
                [x + w + 10.0, WL - h + 4.0],
            ]));
            add_win(
                &mut wins,
                &mut r,
                x + w / 2.0 - 9.0,
                WL - h + 28.0,
                18.0,
                24.0,
                false,
            );
            if h > 100.0 {
                add_win(
                    &mut wins,
                    &mut r,
                    x + w / 2.0 - 9.0,
                    WL - h + 70.0,
                    18.0,
                    24.0,
                    false,
                );
            }
        }
        let boats = [
            (300.0, 1560.0, 300.0, Role::Accent, 0.0),
            (760.0, 1700.0, 380.0, Role::Accent2, 2.0),
            (430.0, 1850.0, 440.0, Role::Ink, 4.0),
        ]
        .into_iter()
        .map(|(x, y, len, role, ph)| {
            let l = len / 2.0;
            let mut hull = Path::new();
            hull.move_to(-l, -34.0)
                .quad_to(0.0, 62.0, l, -34.0)
                .quad_to(0.0, -4.0, -l, -34.0);
            Boat {
                x,
                y,
                role,
                ph,
                hull: Arc::new(hull),
            }
        })
        .collect();
        let mut reeds = Vec::new();
        {
            let mut r3 = Rng::new(83);
            for (bx, by, d) in [(-30.0, 1990.0, 1.0), (1110.0, 1990.0, -1.0)] {
                for _ in 0..14 {
                    let x = bx + d * r3.next() * 120.0;
                    let len = 200.0 + r3.next() * 260.0;
                    let w = 9.0 + r3.next() * 6.0;
                    let a = d * (0.05 + r3.next() * 0.5);
                    let ph = r3.next() * 6.0;
                    reeds.push(Reed {
                        x,
                        y: by,
                        a,
                        ph,
                        blade: Arc::new(poly(&[[-w, 0.0], [0.0, -len], [w, 0.0]])),
                    });
                }
            }
        }
        Lake {
            wins,
            sky,
            peaks,
            hill_l,
            hill_r,
            trees: Arc::new(trees),
            houses: Arc::new(houses),
            boats,
            reeds,
        }
    }

    pub fn draw(&self, g: &mut Painter, c: &Ctx) {
        let (p, t) = (c.p, c.t);
        self.sky.draw(g, p, t, c.z, c.cam_x, 840.0, c.st.sun(t));
        c.layer(g, 0.33, |g| {
            self.peaks.draw(
                g,
                css(p.far, 1.0),
                css(mix(p.far, p.sky_b, 0.25), 1.0),
                css(p.snow, 1.0),
                css(mix(p.snow, p.far, 0.35), 1.0),
            )
        });
        c.count_layer(g, 0.4);
        c.layer(g, 0.5, |g| {
            g.fill_lv(&self.hill_l, css(p.mid, 1.0), 2);
            g.fill_lv(&self.hill_r, css(p.mid, 1.0), 2);
            g.shadow(0);
            g.fill(&self.trees, css(mix(p.mid, p.near, 0.6), 1.0));
        });
        c.layer(g, 0.6, |g| {
            let water = mix(p.sky_b, p.mid, 0.45);
            g.save();
            let mut clip = Path::new();
            clip.rect(-300.0, WL, 1700.0, 700.0);
            g.clip(clip, FillRule::NonZero);
            g.shadow(0);
            g.fill_rect(-300.0, WL, 1700.0, 700.0, css(water, 1.0));
            g.save();
            g.translate(0.0, 2.0 * WL);
            g.scale(1.0, -1.0);
            g.set_alpha(0.55);
            g.fill(&self.peaks.body, css(mix(water, p.far, 0.6), 1.0));
            let hc = css(mix(water, p.mid, 0.7), 1.0);
            g.fill(&self.hill_l, hc);
            g.fill(&self.hill_r, hc);
            g.restore();
            g.set_alpha(1.0);
            let sp = c.st.sun(t);
            if sp > 0.01 {
                let sy = lerp(1400.0, 260.0, sp);
                if sy < WL {
                    let col = css(p.sun, 0.75 * sp);
                    let mut y = WL + 10.0;
                    while y < WL + (WL - sy) * 0.9 && y < 1920.0 {
                        let w = 90.0 * (1.0 - (y - WL) / 700.0) + 30.0 * (t * 2.0 + y * 0.05).sin();
                        g.fill_rect(
                            840.0 - w / 2.0 + 10.0 * (t + y * 0.03).sin(),
                            y,
                            w,
                            8.0,
                            col,
                        );
                        y += 22.0;
                    }
                }
            }
            let ripple = css(mix(water, p.sky_b, 0.45), 0.8);
            let (mut y, mut k) = (WL + 12.0, 0i64);
            while y < 1920.0 {
                let o = 40.0 * (t * 0.8 + k as f64 * 1.7).sin();
                let mut x = -300.0 + ((k * 137) % 260) as f64;
                while x < 1400.0 {
                    g.fill_rect(x + o, y, 90.0 + 40.0 * (k as f64 + x).sin(), 3.0, ripple);
                    x += 260.0;
                }
                y += 18.0 + k as f64 * 0.6;
                k += 1;
            }
            g.restore();
        });
        c.layer(g, 0.75, |g| {
            g.fill_lv(&self.houses, css(p.near, 1.0), 1);
            draw_wins(g, c, &self.wins, p.near);
            g.shadow(0);
            for w in &self.wins {
                let on = c.st.light(w, t) * p.lit;
                if on > 0.02 {
                    let col = css(p.light, 0.35 * on);
                    for k in 0..4 {
                        let kf = k as f64;
                        g.fill_rect(
                            w.x + 2.0 * (t * 2.0 + kf).sin(),
                            WL + (WL - w.y) - 30.0 + kf * 12.0,
                            w.w,
                            6.0,
                            col,
                        );
                    }
                }
            }
        });
        c.layer(g, 0.88, |g| {
            for (i, b) in self.boats.iter().enumerate() {
                g.save();
                g.translate(
                    b.x + 14.0 * (t * 0.25 + b.ph).sin(),
                    b.y + 5.0 * (t * 1.4 + b.ph).sin(),
                );
                g.rotate(0.03 * (t * 1.1 + b.ph).sin());
                g.shadow(0);
                g.save();
                g.scale(1.0, -1.0);
                g.set_alpha(0.3);
                g.translate(0.0, -8.0);
                g.fill(&b.hull, css(mix(p.front, p.sky_b, 0.2), 1.0));
                g.restore();
                g.set_alpha(1.0);
                g.fill_lv(&b.hull, css(mix(p.role(b.role), p.front, 0.15), 1.0), 2);
                if i == 1 {
                    g.fill_rect(-4.0, -130.0, 8.0, 120.0, css(p.front, 1.0));
                }
                g.restore();
            }
        });
        c.layer(g, 1.25, |g| {
            let col = css(mix(p.front, BLACK, 0.3), 1.0);
            for l in &self.reeds {
                g.save();
                g.translate(l.x, l.y);
                g.rotate(l.a + 0.05 * (t * 1.5 + l.ph).sin());
                g.fill_lv(&l.blade, col, 2);
                g.restore();
            }
        });
    }
}
