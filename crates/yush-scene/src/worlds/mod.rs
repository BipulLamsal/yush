//! The four worlds and the drawing helpers they share.

mod city;
mod lake;
mod studio;
mod valley;

use crate::color::{BLACK, Palette, Rgb, Rgba, WHITE, css, mix};
use crate::draw::Painter;
use crate::path::{Path, Pt, cut, poly};
use crate::rng::Rng;
use crate::{Light, State, lerp};
use std::f64::consts::TAU;
use std::sync::Arc;
use yush_timeline::yush_script::World;

/// Everything a world needs to draw one frame.
pub struct Ctx<'a> {
    pub p: &'a Palette,
    pub t: f64,
    /// Camera zoom term (push plus a slow breathing drift).
    pub z: f64,
    /// Camera sideways drift.
    pub cam_x: f64,
    pub st: &'a State<'a>,
    /// Text to draw in the count layer; `None` when text is off.
    pub texts: Option<&'a crate::text::Texts>,
}

impl Ctx<'_> {
    pub fn layer(&self, g: &mut Painter, f: f64, body: impl FnOnce(&mut Painter)) {
        g.layer(f, self.z, self.cam_x, body);
    }

    /// The count layer: numbers sit inside the world, between its layers.
    pub fn count_layer(&self, g: &mut Painter, f: f64) {
        let Some(texts) = self.texts else { return };
        self.layer(g, f, |g| {
            for e in &texts.counts {
                crate::text::draw_count(g, texts, e, self.t, self.p);
            }
        });
    }
}

pub enum Built {
    Valley(Box<valley::Valley>),
    City(Box<city::City>),
    Lake(Box<lake::Lake>),
    Studio(Box<studio::Studio>),
}

pub fn build(w: World) -> Built {
    match w {
        World::Valley => Built::Valley(Box::new(valley::Valley::new())),
        World::City => Built::City(Box::new(city::City::new())),
        World::Lake => Built::Lake(Box::new(lake::Lake::new())),
        World::Studio => Built::Studio(Box::new(studio::Studio::new())),
    }
}

impl Built {
    pub fn lights(&self) -> &[Light] {
        match self {
            Built::Valley(w) => &w.wins,
            Built::City(w) => &w.wins,
            Built::Lake(w) => &w.wins,
            Built::Studio(w) => &w.wins,
        }
    }

    pub fn draw(&self, g: &mut Painter, c: &Ctx) {
        match self {
            Built::Valley(w) => w.draw(g, c),
            Built::City(w) => w.draw(g, c),
            Built::Lake(w) => w.draw(g, c),
            Built::Studio(w) => w.draw(g, c),
        }
    }
}

pub fn add_win(wins: &mut Vec<Light>, r: &mut Rng, x: f64, y: f64, w: f64, h: f64, bulb: bool) {
    let rr = r.next();
    let f = r.next();
    wins.push(Light {
        x,
        y,
        w,
        h,
        r: rr,
        f,
        i: wins.len(),
        bulb,
    });
}

/// The prototype's `drawWins`.
pub fn draw_wins(g: &mut Painter, c: &Ctx, list: &[Light], base: Rgb) {
    let p = c.p;
    let off = css(mix(base, BLACK, 0.3), 1.0);
    g.shadow(0);
    for w in list {
        let on = c.st.light(w, c.t) * p.lit;
        if w.bulb {
            let col = if on > 0.01 {
                css(mix(mix(base, WHITE, 0.2), p.light, on), 1.0)
            } else {
                css(mix(base, WHITE, 0.2), 1.0)
            };
            let mut d = Path::new();
            d.arc(w.x, w.y, w.w, 0.0, TAU, false);
            g.fill_new(d, col, 0);
            if on > 0.01 {
                let mut d = Path::new();
                d.arc(w.x, w.y, w.w * 3.2, 0.0, TAU, false);
                g.fill_new(d, css(p.light, 0.18 * on), 0);
            }
            continue;
        }
        g.fill_rect(w.x, w.y, w.w, w.h, off);
        if on > 0.01 {
            g.fill_rect(
                w.x - 9.0,
                w.y - 9.0,
                w.w + 18.0,
                w.h + 18.0,
                css(p.light, 0.15 * on),
            );
            g.fill_rect(
                w.x,
                w.y,
                w.w,
                w.h,
                css(mix(p.light, [255.0, 246.0, 222.0], w.f * 0.5), on),
            );
        }
    }
}

/// The prototype's `ridge`: alternating peaks and dips.
#[allow(clippy::too_many_arguments)]
pub fn ridge(
    r: &mut Rng,
    x0: f64,
    x1: f64,
    base: f64,
    h_min: f64,
    h_max: f64,
    s_min: f64,
    s_max: f64,
    d_min: f64,
    d_max: f64,
) -> Vec<Pt> {
    let mut pts = vec![[x0, base - d_min]];
    let mut x = x0;
    while x < x1 {
        x += s_min + r.next() * (s_max - s_min);
        pts.push([x, base - (h_min + r.next() * (h_max - h_min))]);
        x += s_min + r.next() * (s_max - s_min);
        pts.push([x, base - (d_min + r.next() * (d_max - d_min))]);
    }
    pts
}

/// A mountain range: body, lit faces, snow caps and their shaded halves.
pub struct Range {
    pub body: Arc<Path>,
    lit: Vec<Arc<Path>>,
    snow: Vec<Arc<Path>>,
    snow_shade: Vec<Arc<Path>>,
}

impl Range {
    pub fn new(pts: &[Pt], base: f64, seed: i64, snow_s: f64, min_h: f64) -> Range {
        let mut outline = vec![[pts[0][0], base + 500.0]];
        outline.extend_from_slice(pts);
        outline.push([pts[pts.len() - 1][0], base + 500.0]);
        let body = Arc::new(cut(&outline, seed, 2.6));
        let (mut lit, mut snow, mut snow_shade) = (Vec::new(), Vec::new(), Vec::new());
        let lp = |a: Pt, b: Pt, u: f64| [lerp(a[0], b[0], u), lerp(a[1], b[1], u)];
        let mut i = 1;
        while i < pts.len() - 1 {
            let (l, a, rr) = (pts[i - 1], pts[i], pts[i + 1]);
            let h = (l[1] + rr[1]) / 2.0 - a[1];
            let si = seed + i as i64;
            lit.push(Arc::new(cut(
                &[l, a, [a[0] + (rr[0] - a[0]) * 0.14, base + 60.0]],
                si,
                1.6,
            )));
            if h > min_h {
                let (pl, pr) = (lp(a, l, snow_s), lp(a, rr, snow_s));
                let jag: Vec<Pt> = (1..6)
                    .map(|k| {
                        let u = k as f64 / 6.0;
                        [
                            lerp(pr[0], pl[0], u),
                            lerp(pr[1], pl[1], u) + if k % 2 == 1 { h * 0.07 } else { -h * 0.015 },
                        ]
                    })
                    .collect();
                let mut cap = vec![a, pr];
                cap.extend_from_slice(&jag);
                cap.push(pl);
                snow.push(Arc::new(cut(&cap, seed + i as i64 * 7, 1.4)));
                let right: Vec<Pt> = jag.iter().copied().filter(|q| q[0] >= a[0]).collect();
                let last_y = right.last().map(|q| q[1]).unwrap_or(pr[1]);
                let mut shade = vec![a, pr];
                shade.extend_from_slice(&right);
                shade.push([a[0] + 3.0, last_y - h * 0.02]);
                snow_shade.push(Arc::new(cut(&shade, seed + i as i64 * 9, 1.2)));
            }
            i += 2;
        }
        Range {
            body,
            lit,
            snow,
            snow_shade,
        }
    }

    pub fn draw(&self, g: &mut Painter, col: Rgba, lit: Rgba, snow: Rgba, snow_s: Rgba) {
        g.fill_lv(&self.body, col, 2);
        g.shadow(0);
        for p in &self.lit {
            g.fill(p, lit);
        }
        for p in &self.snow {
            g.fill(p, snow);
        }
        for p in &self.snow_shade {
            g.fill(p, snow_s);
        }
    }
}

pub fn hill_path(f: impl Fn(f64) -> f64, x0: f64, x1: f64, bottom: f64, seed: i64) -> Path {
    let mut pts = Vec::new();
    let mut x = x0;
    while x <= x1 {
        pts.push([x, f(x)]);
        x += 30.0;
    }
    pts.push([x1, bottom]);
    pts.push([x0, bottom]);
    cut(&pts, seed, 1.5)
}

pub fn pine(x: f64, y: f64, s: f64) -> Path {
    let mut p = Path::new();
    for (top, w, bot) in [
        (-96.0, 30.0, -50.0),
        (-68.0, 40.0, -18.0),
        (-40.0, 50.0, 8.0),
    ] {
        p.move_to(x, y + top * s)
            .line_to(x + w * s, y + bot * s)
            .line_to(x - w * s, y + bot * s)
            .close();
    }
    p.rect(x - 5.0 * s, y + 8.0 * s, 10.0 * s, 16.0 * s);
    p
}

/// A leaf or frond in local coordinates (base at the origin, pointing up).
pub fn leaf(w: f64, len: f64) -> Path {
    let mut p = Path::new();
    p.move_to(0.0, 0.0)
        .quad_to(w, -len * 0.5, 0.0, -len)
        .quad_to(-w, -len * 0.5, 0.0, 0.0);
    p
}

/// A string sagging between two points: the prototype's `y + sag·4u(1−u)`.
pub fn sag(x1: f64, y1: f64, x2: f64, y2: f64, s: f64, u: f64) -> Pt {
    [lerp(x1, x2, u), lerp(y1, y2, u) + s * 4.0 * u * (1.0 - u)]
}

pub fn polyline(pts: impl IntoIterator<Item = Pt>) -> Path {
    let mut p = Path::new();
    for (i, q) in pts.into_iter().enumerate() {
        if i == 0 {
            p.move_to(q[0], q[1]);
        } else {
            p.line_to(q[0], q[1]);
        }
    }
    p
}

pub fn quad(pts: [Pt; 4]) -> Path {
    poly(&pts)
}
