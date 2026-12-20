//! `world city`: Kathmandu rooftops with water tanks, wires and birds.

use super::{Ctx, add_win, draw_wins, hill_path, leaf, polyline, sag};
use crate::color::{BLACK, css, mix};
use crate::draw::Painter;
use crate::path::{Path, cut, poly};
use crate::rng::{Rng, hash};
use crate::{Light, lerp, sky::Sky};
use std::f64::consts::{PI, TAU};
use std::sync::Arc;

struct Bird {
    wire: usize,
    u: f64,
    ph: f64,
}

struct Frond {
    x: f64,
    y: f64,
    a: f64,
    ph: f64,
    path: Arc<Path>,
}

pub struct City {
    pub wins: Vec<Light>,
    sky: Sky,
    hills: Arc<Path>,
    temple: Arc<Path>,
    back: Arc<Path>,
    back_wins: std::ops::Range<usize>,
    fronts: Vec<(Arc<Path>, f64)>,
    tanks: Arc<Path>,
    front_wins: std::ops::Range<usize>,
    /// x1, y1, x2, y2, sag
    wires: Vec<[f64; 5]>,
    birds: Vec<Bird>,
    ledge: Arc<Path>,
    lip: Arc<Path>,
    bulb_wins: std::ops::Range<usize>,
    pot: Arc<Path>,
    plant: Vec<Frond>,
}

impl City {
    pub fn new() -> Self {
        let mut r = Rng::new(17);
        let mut wins = Vec::new();
        let sky = Sky::new(&mut r, 1280.0);
        let hills = Arc::new(hill_path(
            |x| 1290.0 + 40.0 * (x * 0.004 + 0.6).sin() + 18.0 * (x * 0.011).sin(),
            -300.0,
            1380.0,
            1990.0,
            111,
        ));
        let mut temple = Path::new();
        {
            let (tx, ty) = (760.0, 1238.0);
            temple.add(&poly(&[
                [tx - 70.0, ty + 30.0],
                [tx - 70.0, ty + 4.0],
                [tx + 70.0, ty + 4.0],
                [tx + 70.0, ty + 30.0],
            ]));
            let mut d = Path::new();
            d.move_to(tx - 56.0, ty + 6.0)
                .arc(tx, ty + 6.0, 56.0, PI, 0.0, false)
                .close();
            temple.add(&d);
            temple.add(&poly(&[
                [tx - 14.0, ty - 50.0],
                [tx - 14.0, ty - 70.0],
                [tx + 14.0, ty - 70.0],
                [tx + 14.0, ty - 50.0],
            ]));
            temple.add(&poly(&[
                [tx - 12.0, ty - 70.0],
                [tx, ty - 150.0],
                [tx + 12.0, ty - 70.0],
            ]));
        }

        let mut back = Path::new();
        let mut x = -240.0;
        while x < 1340.0 {
            let w = 70.0 + r.next() * 80.0;
            let h = 200.0 + r.next() * 240.0;
            let b = 1560.0;
            back.add(&cut(
                &[
                    [x, b + 300.0],
                    [x, b - h],
                    [x + w, b - h],
                    [x + w, b + 300.0],
                ],
                (120.0 + x) as i64,
                1.4,
            ));
            let mut y = b - h + 26.0;
            while y < b - 20.0 {
                let mut cx = x + 12.0;
                while cx < x + w - 18.0 {
                    if r.next() < 0.55 {
                        add_win(&mut wins, &mut r, cx, y, 10.0, 14.0, false);
                    }
                    cx += 26.0;
                }
                y += 34.0;
            }
            x += w + 4.0 + r.next() * 12.0;
        }
        let back_wins = 0..wins.len();

        let (mut fronts, mut tanks, mut tops) = (Vec::new(), Path::new(), Vec::new());
        let mut x = -200.0;
        while x < 1300.0 {
            let w = 170.0 + r.next() * 110.0;
            let h = 330.0 + r.next() * 260.0;
            let b = 1810.0;
            let mut body = Path::new();
            body.add(&cut(
                &[
                    [x, b + 300.0],
                    [x, b - h],
                    [x + w, b - h],
                    [x + w, b + 300.0],
                ],
                (200.0 + x) as i64,
                1.4,
            ));
            body.add(&poly(&[
                [x - 8.0, b - h],
                [x + w + 8.0, b - h],
                [x + w + 8.0, b - h + 14.0],
                [x - 8.0, b - h + 14.0],
            ]));
            let mut y = b - h + 96.0;
            while y < b - 60.0 {
                if r.next() < 0.6 {
                    body.add(&poly(&[
                        [x - 10.0, y],
                        [x + w * 0.6, y],
                        [x + w * 0.6, y + 10.0],
                        [x - 10.0, y + 10.0],
                    ]));
                }
                y += 116.0;
            }
            let tone = r.next();
            fronts.push((Arc::new(body), tone));
            if r.next() < 0.75 {
                let tx = x + 20.0 + r.next() * (w - 90.0);
                let ty = b - h;
                tanks.add(&poly(&[
                    [tx, ty],
                    [tx, ty - 60.0],
                    [tx + 56.0, ty - 60.0],
                    [tx + 56.0, ty],
                ]));
                let mut e = Path::new();
                e.ellipse(tx + 28.0, ty - 60.0, 28.0, 9.0, 0.0, 0.0, TAU, false);
                tanks.add(&e);
                tanks.add(&poly(&[
                    [tx + 6.0, ty],
                    [tx + 6.0, ty + 2.0],
                    [tx + 50.0, ty + 2.0],
                    [tx + 50.0, ty],
                ]));
            }
            if r.next() < 0.5 {
                let ax = x + w - 30.0;
                tanks.add(&poly(&[
                    [ax, b - h],
                    [ax, b - h - 110.0],
                    [ax + 4.0, b - h - 110.0],
                    [ax + 4.0, b - h],
                ]));
                tanks.add(&poly(&[
                    [ax - 22.0, b - h - 90.0],
                    [ax + 26.0, b - h - 90.0],
                    [ax + 26.0, b - h - 86.0],
                    [ax - 22.0, b - h - 86.0],
                ]));
            }
            tops.push([x + w - 10.0, b - h + 40.0]);
            let mut y = b - h + 44.0;
            while y < b - 40.0 {
                let mut cx = x + 26.0;
                while cx < x + w - 40.0 {
                    add_win(&mut wins, &mut r, cx, y, 22.0, 30.0, false);
                    cx += 50.0;
                }
                y += 58.0;
            }
            x += w + 14.0 + r.next() * 20.0;
        }
        let front_wins = back_wins.end..wins.len();
        let wires: Vec<[f64; 5]> = (0..tops.len() - 1)
            .map(|i| {
                [
                    tops[i][0],
                    tops[i][1],
                    tops[i + 1][0] + 20.0,
                    tops[i + 1][1] + 10.0,
                    60.0 + r.next() * 50.0,
                ]
            })
            .collect();
        let birds = (0..7)
            .map(|_| {
                let wire = (r.next() * wires.len() as f64).floor() as usize;
                let u = 0.2 + r.next() * 0.6;
                let ph = r.next() * 10.0;
                Bird { wire, u, ph }
            })
            .collect();
        let ledge = Arc::new(cut(
            &[
                [-320.0, 1806.0],
                [1400.0, 1806.0],
                [1400.0, 2000.0],
                [-320.0, 2000.0],
            ],
            230,
            1.6,
        ));
        let lip = Arc::new(cut(
            &[
                [-320.0, 1790.0],
                [1400.0, 1790.0],
                [1400.0, 1822.0],
                [-320.0, 1822.0],
            ],
            231,
            1.2,
        ));
        let b0 = wins.len();
        for i in 0..=14 {
            let u = i as f64 / 14.0;
            let x = lerp(-20.0, 1100.0, u);
            let y = lerp(1560.0, 1500.0, u) + 120.0 * 4.0 * u * (1.0 - u);
            add_win(&mut wins, &mut r, x, y + 10.0, 9.0, 9.0, true);
        }
        let bulb_wins = b0..wins.len();
        let pot = Arc::new(cut(
            &[
                [70.0, 1790.0],
                [200.0, 1790.0],
                [184.0, 1690.0],
                [86.0, 1690.0],
            ],
            240,
            1.2,
        ));
        let mut r2 = Rng::new(61);
        let plant = (0..9)
            .map(|k| {
                let x = 135.0 + r2.next() * 20.0 - 10.0;
                let len = 120.0 + r2.next() * 120.0;
                let w = 20.0 + r2.next() * 14.0;
                let a = -1.1 + k as f64 * 0.27 + r2.next() * 0.1;
                let ph = r2.next() * 6.0;
                Frond {
                    x,
                    y: 1700.0,
                    a,
                    ph,
                    path: Arc::new(leaf(w, len)),
                }
            })
            .collect();
        City {
            wins,
            sky,
            hills,
            temple: Arc::new(temple),
            back: Arc::new(back),
            back_wins,
            fronts,
            tanks: Arc::new(tanks),
            front_wins,
            wires,
            birds,
            ledge,
            lip,
            bulb_wins,
            pot,
            plant,
        }
    }

    fn wire_at(&self, i: usize, u: f64) -> [f64; 2] {
        let [x1, y1, x2, y2, s] = self.wires[i];
        sag(x1, y1, x2, y2, s, u)
    }

    pub fn draw(&self, g: &mut Painter, c: &Ctx) {
        let (p, t) = (c.p, c.t);
        self.sky.draw(g, p, t, c.z, c.cam_x, 300.0, c.st.sun(t));
        c.count_layer(g, 0.25);
        c.layer(g, 0.35, |g| {
            g.fill_lv(&self.hills, css(p.far, 1.0), 2);
            g.fill_lv(&self.temple, css(p.far, 1.0), 0);
        });
        c.layer(g, 0.55, |g| {
            g.fill_lv(&self.back, css(p.mid, 1.0), 2);
            draw_wins(g, c, &self.wins[self.back_wins.clone()], p.mid);
        });
        c.layer(g, 0.8, |g| {
            for (body, tone) in &self.fronts {
                let (other, u) = if *tone < 0.5 {
                    (p.mid, 0.25)
                } else {
                    (p.accent, 0.14)
                };
                g.fill_lv(body, css(mix(p.near, other, u), 1.0), 2);
            }
            g.fill_lv(&self.tanks, css(mix(p.near, p.front, 0.55), 1.0), 1);
            draw_wins(g, c, &self.wins[self.front_wins.clone()], p.near);
        });
        c.layer(g, 0.86, |g| {
            g.shadow(0);
            let wire_col = css(mix(p.front, p.ink, 0.18), 1.0);
            for i in 0..self.wires.len() {
                g.stroke(
                    polyline((0..=20).map(|k| self.wire_at(i, k as f64 / 20.0))),
                    wire_col,
                    3.0,
                );
            }
            let bc = css(p.front, 1.0);
            for b in &self.birds {
                let k = (t * 0.6 + b.ph).floor();
                let hop = (((t * 0.6 + b.ph - k) * PI * 6.0).sin()).max(0.0)
                    * if hash(k as i64, b.wire as i64) < 0.3 {
                        14.0
                    } else {
                        0.0
                    };
                let u = b.u + (hash(k as i64, 7) - 0.5) * 0.02;
                let q = self.wire_at(b.wire, u);
                let mut path = Path::new();
                path.ellipse(q[0], q[1] - 12.0 - hop, 11.0, 8.0, 0.0, 0.0, TAU, false);
                path.move_to(q[0] + 8.0, q[1] - 18.0 - hop);
                path.arc(q[0] + 9.0, q[1] - 20.0 - hop, 6.0, 0.0, TAU, false);
                path.move_to(q[0] - 9.0, q[1] - 12.0 - hop)
                    .line_to(q[0] - 22.0, q[1] - 6.0 - hop)
                    .line_to(q[0] - 8.0, q[1] - 6.0 - hop);
                g.fill_new(path, bc, 0);
            }
        });
        c.layer(g, 1.15, |g| {
            g.fill_lv(&self.ledge, css(mix(p.front, BLACK, 0.2), 1.0), 2);
            g.fill_lv(&self.lip, css(mix(p.front, p.ink, 0.08), 1.0), 1);
            g.shadow(0);
            let bulbs = &self.wins[self.bulb_wins.clone()];
            g.stroke(
                polyline(bulbs.iter().map(|b| [b.x, b.y - 10.0])),
                css(mix(p.front, p.ink, 0.25), 1.0),
                2.0,
            );
            draw_wins(g, c, bulbs, p.front);
            let leaf_col = css(mix(p.near, p.front, 0.4), 1.0);
            for l in &self.plant {
                g.save();
                g.translate(l.x, l.y);
                g.rotate(l.a + 0.06 * (t * 1.1 + l.ph).sin());
                g.fill_lv(&l.path, leaf_col, 1);
                g.restore();
            }
            g.fill_lv(&self.pot, css(mix(p.accent, p.front, 0.35), 1.0), 2);
        });
    }
}
