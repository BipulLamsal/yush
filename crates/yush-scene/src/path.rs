//! Paths built like a canvas `Path2D`, so prototype geometry ports line by line.

use crate::rng::vnoise;
use std::f64::consts::{PI, TAU};

pub type Pt = [f64; 2];

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Cmd {
    MoveTo(Pt),
    LineTo(Pt),
    QuadTo(Pt, Pt),
    CubicTo(Pt, Pt, Pt),
    Close,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Path {
    pub cmds: Vec<Cmd>,
    /// Start of the current subpath and the current point, as canvas tracks them.
    start: Option<Pt>,
    cur: Option<Pt>,
}

impl Path {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn move_to(&mut self, x: f64, y: f64) -> &mut Self {
        self.cmds.push(Cmd::MoveTo([x, y]));
        self.start = Some([x, y]);
        self.cur = Some([x, y]);
        self
    }

    pub fn line_to(&mut self, x: f64, y: f64) -> &mut Self {
        if self.cur.is_none() {
            return self.move_to(x, y);
        }
        self.cmds.push(Cmd::LineTo([x, y]));
        self.cur = Some([x, y]);
        self
    }

    pub fn quad_to(&mut self, cx: f64, cy: f64, x: f64, y: f64) -> &mut Self {
        if self.cur.is_none() {
            self.move_to(cx, cy);
        }
        self.cmds.push(Cmd::QuadTo([cx, cy], [x, y]));
        self.cur = Some([x, y]);
        self
    }

    pub fn cubic_to(&mut self, c1: Pt, c2: Pt, p: Pt) {
        if self.cur.is_none() {
            self.move_to(c1[0], c1[1]);
        }
        self.cmds.push(Cmd::CubicTo(c1, c2, p));
        self.cur = Some(p);
    }

    pub fn close(&mut self) -> &mut Self {
        if self.cur.is_some() {
            self.cmds.push(Cmd::Close);
            self.cur = self.start;
        }
        self
    }

    /// `rect(x, y, w, h)`: a closed subpath; the current point ends at (x, y).
    pub fn rect(&mut self, x: f64, y: f64, w: f64, h: f64) -> &mut Self {
        self.move_to(x, y)
            .line_to(x + w, y)
            .line_to(x + w, y + h)
            .line_to(x, y + h)
            .close();
        self.cur = Some([x, y]);
        self.start = Some([x, y]);
        self
    }

    /// `arc(x, y, r, a0, a1, anticlockwise)` with Chromium's angle rules.
    pub fn arc(&mut self, cx: f64, cy: f64, r: f64, a0: f64, a1: f64, ccw: bool) -> &mut Self {
        self.ellipse(cx, cy, r, r, 0.0, a0, a1, ccw)
    }

    /// `ellipse(x, y, rx, ry, rotation, a0, a1, anticlockwise)`.
    #[allow(clippy::too_many_arguments)]
    pub fn ellipse(
        &mut self,
        cx: f64,
        cy: f64,
        rx: f64,
        ry: f64,
        rot: f64,
        a0: f64,
        a1: f64,
        ccw: bool,
    ) -> &mut Self {
        let end = adjust_end_angle(a0, a1, ccw);
        let (sr, cr) = rot.sin_cos();
        let at = |a: f64| {
            let (x, y) = (rx * a.cos(), ry * a.sin());
            [cx + x * cr - y * sr, cy + x * sr + y * cr]
        };
        let p0 = at(a0);
        if self.cur.is_some() {
            self.line_to(p0[0], p0[1]);
        } else {
            self.move_to(p0[0], p0[1]);
        }
        let sweep = end - a0;
        let n = ((sweep.abs() / (PI / 2.0)).ceil() as usize).max(1);
        let step = sweep / n as f64;
        let k = 4.0 / 3.0 * (step / 4.0).tan();
        let deriv = |a: f64| {
            let (dx, dy) = (-rx * a.sin(), ry * a.cos());
            [dx * cr - dy * sr, dx * sr + dy * cr]
        };
        for i in 0..n {
            let (s, e) = (a0 + step * i as f64, a0 + step * (i + 1) as f64);
            let (ps, pe, ds, de) = (at(s), at(e), deriv(s), deriv(e));
            self.cubic_to(
                [ps[0] + k * ds[0], ps[1] + k * ds[1]],
                [pe[0] - k * de[0], pe[1] - k * de[1]],
                pe,
            );
        }
        self
    }

    /// `addPath(other)`.
    pub fn add(&mut self, other: &Path) -> &mut Self {
        self.cmds.extend_from_slice(&other.cmds);
        self.start = other.start.or(self.start);
        self.cur = other.cur.or(self.cur);
        self
    }

    /// Bounding box of all points, including control points.
    pub fn bounds(&self) -> Option<[f64; 4]> {
        let mut b: Option<[f64; 4]> = None;
        let mut add = |p: Pt| {
            let e = b.get_or_insert([p[0], p[1], p[0], p[1]]);
            e[0] = e[0].min(p[0]);
            e[1] = e[1].min(p[1]);
            e[2] = e[2].max(p[0]);
            e[3] = e[3].max(p[1]);
        };
        for c in &self.cmds {
            match *c {
                Cmd::MoveTo(p) | Cmd::LineTo(p) => add(p),
                Cmd::QuadTo(a, p) => {
                    add(a);
                    add(p)
                }
                Cmd::CubicTo(a, b2, p) => {
                    add(a);
                    add(b2);
                    add(p)
                }
                Cmd::Close => {}
            }
        }
        b
    }
}

/// Chromium's `adjustEndAngle` for arcs and ellipses.
fn adjust_end_angle(start: f64, end: f64, ccw: bool) -> f64 {
    if !ccw && end - start >= TAU {
        start + TAU
    } else if ccw && start - end >= TAU {
        start - TAU
    } else if !ccw && start > end {
        start + (TAU - (start - end) % TAU)
    } else if ccw && start < end {
        start - (TAU - (end - start) % TAU)
    } else {
        end
    }
}

/// The prototype's `P2(pts)`: a closed polygon.
pub fn poly(pts: &[Pt]) -> Path {
    let mut p = Path::new();
    for (i, q) in pts.iter().enumerate() {
        if i == 0 {
            p.move_to(q[0], q[1]);
        } else {
            p.line_to(q[0], q[1]);
        }
    }
    p.close();
    p
}

/// Cut-paper edges: subdivide each edge (~22 px steps) and nudge it along
/// its normal with seeded noise. The prototype's `wobble`.
pub fn wobble(pts: &[Pt], seed: i64, amp: f64) -> Vec<Pt> {
    const STEP: f64 = 22.0;
    let mut out = Vec::new();
    let mut d = 0.0;
    for i in 0..pts.len() {
        let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let l = dx.hypot(dy);
        let n = (l / STEP).ceil().max(1.0) as usize;
        let ll = if l == 0.0 { 1.0 } else { l };
        let (nx, ny) = (-dy / ll, dx / ll);
        for k in 0..n {
            let u = k as f64 / n as f64;
            let o = vnoise((d + u * l) / 38.0, seed) * amp;
            out.push([a[0] + dx * u + nx * o, a[1] + dy * u + ny * o]);
        }
        d += l;
    }
    out
}

/// The prototype's `cut(pts, seed, amp)`.
pub fn cut(pts: &[Pt], seed: i64, amp: f64) -> Path {
    poly(&wobble(pts, seed, amp))
}

pub fn disc(x: f64, y: f64, r: f64) -> Path {
    let mut p = Path::new();
    p.arc(x, y, r, 0.0, TAU, false);
    p
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arc_angles_follow_chromium() {
        assert!((adjust_end_angle(PI, 0.0, false) - TAU).abs() < 1e-12);
        assert!((adjust_end_angle(1.25 * PI, 0.0, false) - TAU).abs() < 1e-12);
        assert!((adjust_end_angle(0.0, TAU, true) + TAU).abs() < 1e-12);
        assert!((adjust_end_angle(0.0, TAU, false) - TAU).abs() < 1e-12);
    }

    #[test]
    fn arc_lands_on_its_end_point() {
        let mut p = Path::new();
        p.arc(10.0, 20.0, 5.0, 0.0, PI, false);
        match p.cmds.last().unwrap() {
            Cmd::CubicTo(_, _, e) => {
                assert!((e[0] - 5.0).abs() < 1e-9 && (e[1] - 20.0).abs() < 1e-9)
            }
            c => panic!("{c:?}"),
        }
    }
}
