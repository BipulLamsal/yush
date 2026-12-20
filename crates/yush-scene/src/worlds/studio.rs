//! `world studio`: abstract paper shapes for product stories.

use super::{Ctx, add_win, draw_wins};
use crate::color::{Role, css, mix};
use crate::draw::{FillRule, Painter};
use crate::path::{Path, cut, disc, poly};
use crate::rng::Rng;
use crate::{HEIGHT, Light, WIDTH, lerp};
use std::f64::consts::{PI, TAU};
use std::sync::Arc;

struct Dot {
    x: f64,
    y: f64,
    r: f64,
    v: f64,
    ph: f64,
}

struct Confetti {
    x: f64,
    y0: f64,
    v: f64,
    spin: f64,
    ph: f64,
    role: Role,
    shape: Arc<Path>,
}

pub struct Studio {
    pub wins: Vec<Light>,
    big: Arc<Path>,
    arch: Arc<Path>,
    tower: Arc<Path>,
    strip: Arc<Path>,
    ring: Arc<Path>,
    floor: Arc<Path>,
    dots: Vec<Dot>,
    confetti: Vec<Confetti>,
}

impl Studio {
    pub fn new() -> Self {
        let mut r = Rng::new(37);
        let mut wins = Vec::new();
        let mut arch = Path::new();
        arch.move_to(-220.0, 420.0)
            .line_to(-220.0, 0.0)
            .arc(0.0, 0.0, 220.0, PI, 0.0, false)
            .line_to(220.0, 420.0)
            .close();
        let tower = cut(
            &[
                [-120.0, -480.0],
                [120.0, -480.0],
                [120.0, 480.0],
                [-120.0, 480.0],
            ],
            401,
            1.2,
        );
        let strip = cut(
            &[
                [-700.0, -60.0],
                [700.0, -60.0],
                [700.0, 60.0],
                [-700.0, 60.0],
            ],
            403,
            1.4,
        );
        for row in 0..9 {
            for col in 0..4 {
                add_win(
                    &mut wins,
                    &mut r,
                    -84.0 + col as f64 * 48.0,
                    -430.0 + row as f64 * 96.0,
                    28.0,
                    40.0,
                    false,
                );
            }
        }
        let dots = (0..18)
            .map(|_| {
                let x = r.next() * 1080.0;
                let y = 200.0 + r.next() * 1300.0;
                let rr = 10.0 + r.next() * 26.0;
                let v = 0.3 + r.next() * 0.6;
                let ph = r.next() * 6.0;
                Dot { x, y, r: rr, v, ph }
            })
            .collect();
        let floor = cut(
            &[
                [-320.0, 1660.0],
                [1400.0, 1640.0],
                [1400.0, 2000.0],
                [-320.0, 2000.0],
            ],
            405,
            1.6,
        );
        let mut ring = Path::new();
        ring.arc(0.0, 0.0, 190.0, 0.0, TAU, false)
            .arc(0.0, 0.0, 120.0, 0.0, TAU, true);
        let confetti = (0..14)
            .map(|_| {
                let x = r.next() * 1080.0;
                let y0 = r.next() * 1900.0;
                let s = 14.0 + r.next() * 18.0;
                let v = 40.0 + r.next() * 50.0;
                let spin = (r.next() - 0.5) * 2.0;
                let ph = r.next() * 6.0;
                let role = if r.next() < 0.5 {
                    Role::Accent
                } else {
                    Role::Accent2
                };
                Confetti {
                    x,
                    y0,
                    v,
                    spin,
                    ph,
                    role,
                    shape: Arc::new(poly(&[[-s, s * 0.6], [s, s * 0.6], [0.0, -s]])),
                }
            })
            .collect();
        Studio {
            wins,
            big: Arc::new(disc(0.0, 0.0, 400.0)),
            arch: Arc::new(arch),
            tower: Arc::new(tower),
            strip: Arc::new(strip),
            ring: Arc::new(ring),
            floor: Arc::new(floor),
            dots,
            confetti,
        }
    }

    pub fn draw(&self, g: &mut Painter, c: &Ctx) {
        let (p, t) = (c.p, c.t);
        g.fill_rect(-10.0, -10.0, WIDTH + 20.0, HEIGHT + 20.0, css(p.sky_a, 1.0));
        let line = css(mix(p.sky_a, p.sky_b, 0.18), 1.0);
        let mut y = 0.0;
        while y < HEIGHT {
            g.fill_rect(0.0, y, WIDTH, 2.0, line);
            y += 120.0;
        }
        if p.stars > 0.02 {
            g.shadow(0);
            for d in &self.dots {
                g.set_alpha(p.stars * (0.5 + 0.5 * (t * 2.0 + d.ph).sin()));
                let mut dot = Path::new();
                dot.arc(d.x, d.y * 0.7, 4.0, 0.0, TAU, false);
                g.fill_new(dot, css(p.ink, 1.0), 0);
            }
            g.set_alpha(1.0);
        }
        c.layer(g, 0.12, |g| {
            g.at(770.0 + 20.0 * (t * 0.3).sin(), 560.0, 0.0, |g| {
                g.fill_lv(&self.big, css(p.accent, 1.0), 2)
            });
            let s = c.st.sun(t);
            if s > 0.001 {
                g.at(260.0, lerp(2100.0, 420.0, s), 0.0, |g| {
                    g.fill_new(disc(0.0, 0.0, 150.0), css(p.sun, 1.0), 2)
                });
            }
            if p.moon > 0.02 {
                g.set_alpha(p.moon);
                g.save();
                let mut cl = Path::new();
                cl.rect(0.0, 0.0, WIDTH, HEIGHT);
                cl.arc(300.0, 300.0, 70.0, 0.0, TAU, false);
                g.clip(cl, FillRule::EvenOdd);
                g.fill_new(disc(270.0, 320.0, 80.0), css(p.ink, 1.0), 2);
                g.restore();
                g.set_alpha(1.0);
            }
        });
        c.count_layer(g, 0.25);
        c.layer(g, 0.3, |g| {
            g.at(150.0, 1020.0 + 14.0 * (t * 0.5).sin(), t * 0.05, |g| {
                g.fill_lv(&self.ring, css(mix(p.far, p.sky_a, 0.2), 1.0), 2)
            })
        });
        c.layer(g, 0.4, |g| {
            g.at(540.0, 1290.0, -0.18 + 0.02 * (t * 0.4).sin(), |g| {
                g.fill_lv(&self.strip, css(p.accent2, 1.0), 2)
            })
        });
        c.layer(g, 0.45, |g| {
            for k in &self.confetti {
                let y = ((k.y0 + t * k.v) % 2100.0) - 100.0;
                let x = k.x + 30.0 * (t * 0.7 + k.ph).sin();
                g.at(x, y, k.ph + t * k.spin, |g| {
                    g.fill_lv(&k.shape, css(p.role(k.role), 1.0), 1)
                });
            }
        });
        c.layer(g, 0.55, |g| {
            g.at(260.0, 1260.0, 0.0, |g| {
                g.fill_lv(&self.arch, css(p.mid, 1.0), 2)
            })
        });
        c.layer(g, 0.7, |g| {
            g.at(830.0, 1180.0, 0.04 * (t * 0.25).sin(), |g| {
                g.fill_lv(&self.tower, css(p.near, 1.0), 2);
                draw_wins(g, c, &self.wins, p.near);
            })
        });
        c.layer(g, 0.9, |g| {
            g.fill_lv(&self.floor, css(p.front, 1.0), 2);
            for (i, d) in self.dots.iter().take(7).enumerate() {
                let y = 1640.0 - (t * d.v * 2.0 + d.ph).sin().abs() * 40.0 - d.r;
                let col = if i % 2 == 1 { p.accent } else { p.accent2 };
                g.fill_new(disc(120.0 + i as f64 * 140.0, y, d.r), css(col, 1.0), 2);
            }
        });
    }
}
