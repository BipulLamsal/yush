//! `world valley`: a Himalayan town under two snow ranges.

use super::{Ctx, Range, add_win, draw_wins, hill_path, leaf, pine, polyline, quad, ridge, sag};
use crate::color::{BLACK, WHITE, css, mix};
use crate::draw::Painter;
use crate::path::{Path, cut, poly};
use crate::rng::Rng;
use crate::{Light, sky::Sky};
use std::f64::consts::PI;
use std::sync::Arc;

const G: f64 = 1745.0;
const STUPA_X: f64 = 990.0;

struct Leaf {
    x: f64,
    y: f64,
    a: f64,
    ph: f64,
    path: Arc<Path>,
}

pub struct Valley {
    pub wins: Vec<Light>,
    sky: Sky,
    far: Range,
    mid: Range,
    hill_far: Arc<Path>,
    hill_near: Arc<Path>,
    pines_far: Arc<Path>,
    pines_near: Arc<Path>,
    town: Arc<Path>,
    ground: Arc<Path>,
    leaves: Vec<Leaf>,
}

fn hill_f(x: f64) -> f64 {
    1500.0 + 28.0 * (x * 0.0058 + 1.0).sin() + 14.0 * (x * 0.016).sin()
}

fn hill_n(x: f64) -> f64 {
    1600.0 + 24.0 * (x * 0.0066 + 2.4).sin() + 12.0 * (x * 0.019).sin()
}

impl Valley {
    pub fn new() -> Self {
        let mut r = Rng::new(7);
        let mut wins = Vec::new();
        let sky = Sky::new(&mut r, 1240.0);
        let far = Range::new(
            &ridge(
                &mut r, -320.0, 1400.0, 1330.0, 470.0, 700.0, 120.0, 170.0, 180.0, 300.0,
            ),
            1330.0,
            11,
            0.3,
            200.0,
        );
        let mid = Range::new(
            &ridge(
                &mut r, -320.0, 1400.0, 1440.0, 260.0, 400.0, 140.0, 190.0, 90.0, 170.0,
            ),
            1440.0,
            23,
            0.22,
            250.0,
        );
        let hill_far = Arc::new(hill_path(hill_f, -300.0, 1380.0, 1990.0, 31));
        let hill_near = Arc::new(hill_path(hill_n, -300.0, 1380.0, 1990.0, 37));

        let (mut pf, mut pn) = (Path::new(), Path::new());
        {
            let mut r2 = Rng::new(41);
            let mut x = -260.0;
            while x < 1340.0 {
                let s = 0.55 + r2.next() * 0.6;
                if r2.next() < 0.5 {
                    pf.add(&pine(x, hill_f(x) + 10.0, s * 0.8));
                } else {
                    pn.add(&pine(x, hill_n(x) + 12.0, s));
                }
                x += 24.0 + r2.next() * 36.0;
            }
        }

        let mut town = Path::new();
        for (bi, &(x, w, h)) in [
            (300.0, 150.0, 210.0),
            (470.0, 120.0, 290.0),
            (610.0, 170.0, 340.0),
            (795.0, 110.0, 190.0),
        ]
        .iter()
        .enumerate()
        {
            town.add(&cut(
                &[[x, G + 4.0], [x, G - h], [x + w, G - h], [x + w, G + 4.0]],
                60 + bi as i64,
                1.2,
            ));
            town.add(&cut(
                &[
                    [x - 16.0, G - h + 6.0],
                    [x + w + 16.0, G - h + 6.0],
                    [x + w - 4.0, G - h - 38.0],
                    [x + 4.0, G - h - 38.0],
                ],
                70 + bi as i64,
                1.2,
            ));
            let cols = ((w - 30.0) / 32.0).floor().max(1.0) as usize;
            let rows = ((h - 70.0) / 46.0).floor().max(1.0) as usize;
            let gx = x + (w - cols as f64 * 32.0) / 2.0 + 8.0;
            for row in 0..rows {
                for col in 0..cols {
                    add_win(
                        &mut wins,
                        &mut r,
                        gx + col as f64 * 32.0,
                        G - h + 40.0 + row as f64 * 46.0,
                        16.0,
                        22.0,
                        false,
                    );
                }
            }
        }
        let px = 170.0;
        town.add(&cut(
            &[
                [px - 56.0, G + 4.0],
                [px - 56.0, G - 120.0],
                [px + 56.0, G - 120.0],
                [px + 56.0, G + 4.0],
            ],
            81,
            1.2,
        ));
        for (i, w, y) in [
            (0, 150.0, G - 120.0),
            (1, 118.0, G - 205.0),
            (2, 86.0, G - 285.0),
        ] {
            town.add(&cut(
                &[
                    [px - w, y + 8.0],
                    [px - w * 0.55, y - 42.0],
                    [px + w * 0.55, y - 42.0],
                    [px + w, y + 8.0],
                    [px + w * 0.7, y],
                    [px - w * 0.7, y],
                ],
                90 + i,
                1.2,
            ));
            if i < 2 {
                town.add(&poly(&[
                    [px - w * 0.42, y - 40.0],
                    [px - w * 0.42, y - 82.0],
                    [px + w * 0.42, y - 82.0],
                    [px + w * 0.42, y - 40.0],
                ]));
            }
        }
        town.add(&poly(&[
            [px - 5.0, G - 325.0],
            [px, G - 385.0],
            [px + 5.0, G - 325.0],
        ]));
        add_win(&mut wins, &mut r, px - 9.0, G - 90.0, 18.0, 26.0, false);
        add_win(&mut wins, &mut r, px - 8.0, G - 178.0, 16.0, 20.0, false);
        let sx = STUPA_X;
        let mut dome = Path::new();
        dome.move_to(sx - 150.0, G + 4.0)
            .arc(sx, G, 150.0, PI, 0.0, false)
            .line_to(sx + 150.0, G + 4.0)
            .close();
        town.add(&dome);
        town.add(&poly(&[
            [sx - 38.0, G - 148.0],
            [sx - 38.0, G - 205.0],
            [sx + 38.0, G - 205.0],
            [sx + 38.0, G - 148.0],
        ]));
        town.add(&poly(&[
            [sx - 30.0, G - 205.0],
            [sx, G - 345.0],
            [sx + 30.0, G - 205.0],
        ]));
        let ground = Arc::new(cut(
            &[
                [-320.0, G - 2.0],
                [1400.0, G - 2.0],
                [1400.0, 2000.0],
                [-320.0, 2000.0],
            ],
            95,
            1.5,
        ));

        let mut leaves = Vec::new();
        {
            let mut r3 = Rng::new(53);
            for (bx, by, dir) in [(-40.0, 1960.0, 1.0), (1120.0, 1980.0, -1.0)] {
                for _ in 0..7 {
                    let x = bx + dir * r3.next() * 90.0;
                    let len = 230.0 + r3.next() * 190.0;
                    let w = 34.0 + r3.next() * 22.0;
                    let a = dir * (0.15 + r3.next() * 0.85);
                    let ph = r3.next() * 6.0;
                    leaves.push(Leaf {
                        x,
                        y: by,
                        a,
                        ph,
                        path: Arc::new(leaf(w, len)),
                    });
                }
            }
        }
        Valley {
            wins,
            sky,
            far,
            mid,
            hill_far,
            hill_near,
            pines_far: Arc::new(pf),
            pines_near: Arc::new(pn),
            town: Arc::new(town),
            ground,
            leaves,
        }
    }

    pub fn draw(&self, g: &mut Painter, c: &Ctx) {
        let (p, t) = (c.p, c.t);
        self.sky.draw(g, p, t, c.z, c.cam_x, 780.0, c.st.sun(t));
        c.count_layer(g, 0.25);
        c.layer(g, 0.35, |g| {
            self.far.draw(
                g,
                css(p.far, 1.0),
                css(mix(p.far, p.sky_b, 0.25), 1.0),
                css(mix(p.snow, p.far, 0.08), 1.0),
                css(mix(p.snow, p.far, 0.38), 1.0),
            )
        });
        c.layer(g, 0.5, |g| {
            self.mid.draw(
                g,
                css(p.mid, 1.0),
                css(mix(p.mid, p.sky_b, 0.2), 1.0),
                css(p.snow, 1.0),
                css(mix(p.snow, p.mid, 0.35), 1.0),
            )
        });
        c.layer(g, 0.64, |g| {
            g.fill_lv(&self.hill_far, css(mix(p.mid, p.near, 0.5), 1.0), 2);
            g.shadow(0);
            g.fill(&self.pines_far, css(mix(p.near, p.front, 0.25), 1.0));
        });
        c.layer(g, 0.8, |g| {
            g.fill_lv(&self.hill_near, css(p.near, 1.0), 2);
            g.shadow(0);
            g.fill(&self.pines_near, css(mix(p.near, p.front, 0.6), 1.0));
        });
        c.layer(g, 1.0, |g| {
            let col = css(p.front, 1.0);
            g.fill_lv(&self.town, col, 2);
            g.fill_lv(&self.ground, col, 0);
            prayer_flags(
                g,
                c,
                &[
                    [STUPA_X, G - 335.0, 1240.0, G - 160.0],
                    [STUPA_X, G - 335.0, 720.0, G - 70.0],
                ],
            );
            draw_wins(g, c, &self.wins, p.front);
        });
        c.layer(g, 1.3, |g| {
            let col = css(mix(p.front, BLACK, 0.35), 1.0);
            for l in &self.leaves {
                g.save();
                g.translate(l.x, l.y);
                g.rotate(l.a + 0.05 * (t * 1.3 + l.ph).sin());
                g.fill_lv(&l.path, col, 2);
                g.restore();
            }
        });
    }
}

/// Strings of prayer flags fluttering from the stupa.
fn prayer_flags(g: &mut Painter, c: &Ctx, lines: &[[f64; 4]]) {
    let p = c.p;
    let fc: Vec<_> = ["#2f6fd6", "#f2f2f2", "#d64b3f", "#3aa45a", "#f2c94c"]
        .iter()
        .map(|h| {
            let v = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).unwrap() as f64;
            css(mix([v(1), v(3), v(5)], p.front, 0.3), 1.0)
        })
        .collect();
    for (li, &[x1, y1, x2, y2]) in lines.iter().enumerate() {
        g.shadow(0);
        g.stroke(
            polyline((0..=24).map(|i| sag(x1, y1, x2, y2, 70.0, i as f64 / 24.0))),
            css(mix(p.front, WHITE, 0.3), 0.7),
            2.0,
        );
        for i in 1..14 {
            let [x, y] = sag(x1, y1, x2, y2, 70.0, i as f64 / 14.0);
            let wv = (c.t * 3.0 + i as f64 * 0.8 + li as f64).sin() * 6.0;
            g.fill_new(
                quad([
                    [x - 10.0, y],
                    [x + 10.0, y],
                    [x + 10.0 + wv, y + 26.0],
                    [x - 10.0 + wv, y + 26.0],
                ]),
                fc[i % 5],
                1,
            );
        }
    }
}
