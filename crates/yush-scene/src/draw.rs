//! The draw list: the boundary between the scene and the renderer. All
//! colours are resolved; the renderer knows nothing about moods or stories.
//!
//! `Painter` records it with canvas-style state (save/restore, transforms,
//! global alpha, shadows, clips) so the prototype's drawing code ports line
//! by line.

use crate::color::{Rgb, Rgba, css};
use crate::path::Path;
use std::sync::Arc;

/// A 2D affine transform `[a, b, c, d, e, f]`, like canvas `setTransform`:
/// x' = a·x + c·y + e, y' = b·x + d·y + f.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Affine(pub [f64; 6]);

impl Affine {
    pub const IDENTITY: Affine = Affine([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);

    pub fn then(self, n: Affine) -> Affine {
        let [a, b, c, d, e, f] = self.0;
        let [na, nb, nc, nd, ne, nf] = n.0;
        Affine([
            a * na + c * nb,
            b * na + d * nb,
            a * nc + c * nd,
            b * nc + d * nd,
            a * ne + c * nf + e,
            b * ne + d * nf + f,
        ])
    }

    pub fn apply(&self, p: [f64; 2]) -> [f64; 2] {
        let [a, b, c, d, e, f] = self.0;
        [a * p[0] + c * p[1] + e, b * p[0] + d * p[1] + f]
    }

    /// Average scale factor (for stroke widths).
    pub fn scale_factor(&self) -> f64 {
        let [a, b, c, d, ..] = self.0;
        (a * d - b * c).abs().sqrt()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FillRule {
    NonZero,
    EvenOdd,
}

/// A canvas drop shadow. Blur and offset are in canvas pixels and, as on a
/// canvas, ignore the current transform. `blur` is canvas `shadowBlur`
/// (Gaussian sigma = blur / 2).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shadow {
    pub color: Rgba,
    pub blur: f32,
    pub dx: f32,
    pub dy: f32,
}

#[derive(Debug, Clone)]
pub struct Clip {
    pub path: Arc<Path>,
    pub xf: Affine,
    pub rule: FillRule,
}

#[derive(Debug, Clone)]
pub enum Op {
    Fill {
        path: Arc<Path>,
        xf: Affine,
        color: Rgba,
        rule: FillRule,
        shadow: Option<Shadow>,
        /// Index into `DrawList::clips`.
        clip: Option<usize>,
    },
    Stroke {
        path: Arc<Path>,
        xf: Affine,
        color: Rgba,
        width: f32,
        clip: Option<usize>,
    },
    /// Soft-light blend of the paper grain tile over the whole frame.
    Grain { alpha: f32 },
}

/// Everything needed to draw one frame on the 1080x1920 canvas.
#[derive(Debug, Clone, Default)]
pub struct DrawList {
    pub clips: Vec<Clip>,
    pub ops: Vec<Op>,
}

#[derive(Clone)]
struct State {
    xf: Affine,
    alpha: f64,
    shadow: u8,
    /// A shadow set with `shadow_custom` (colour, alpha, blur, offset y);
    /// replaces the level until `shadow` is called again.
    custom: Option<(Rgb, f64, f32, f32)>,
    clip: Option<usize>,
}

/// Records a draw list with canvas semantics.
pub struct Painter {
    pub list: DrawList,
    state: State,
    stack: Vec<State>,
    /// Shadow ink for this frame (from the palette).
    shadow_rgb: Rgb,
}

impl Painter {
    pub fn new(shadow_rgb: Rgb) -> Self {
        Painter {
            list: DrawList::default(),
            state: State {
                xf: Affine::IDENTITY,
                alpha: 1.0,
                shadow: 0,
                custom: None,
                clip: None,
            },
            stack: Vec::new(),
            shadow_rgb,
        }
    }

    pub fn save(&mut self) {
        self.stack.push(self.state.clone());
    }

    pub fn restore(&mut self) {
        self.state = self.stack.pop().expect("restore without save");
    }

    pub fn translate(&mut self, x: f64, y: f64) {
        self.state.xf = self.state.xf.then(Affine([1.0, 0.0, 0.0, 1.0, x, y]));
    }

    pub fn scale(&mut self, sx: f64, sy: f64) {
        self.state.xf = self.state.xf.then(Affine([sx, 0.0, 0.0, sy, 0.0, 0.0]));
    }

    pub fn rotate(&mut self, a: f64) {
        let (s, c) = a.sin_cos();
        self.state.xf = self.state.xf.then(Affine([c, s, -s, c, 0.0, 0.0]));
    }

    pub fn set_alpha(&mut self, a: f64) {
        self.state.alpha = a;
    }

    /// The prototype's `shadow(level)`: 0 none, 1 small, 2 large.
    pub fn shadow(&mut self, level: u8) {
        self.state.shadow = level;
        self.state.custom = None;
    }

    /// A canvas shadow with its own colour, blur and downward offset.
    pub fn shadow_custom(&mut self, rgb: Rgb, alpha: f64, blur: f32, dy: f32) {
        self.state.custom = Some((rgb, alpha, blur, dy));
    }

    pub fn clip(&mut self, path: Path, rule: FillRule) {
        assert!(
            self.state.clip.is_none(),
            "nested clips are not supported yet"
        );
        self.list.clips.push(Clip {
            path: Arc::new(path),
            xf: self.state.xf,
            rule,
        });
        self.state.clip = Some(self.list.clips.len() - 1);
    }

    fn resolved(&self, c: Rgba) -> Rgba {
        Rgba {
            a: (c.a as f64 * self.state.alpha) as f32,
            ..c
        }
    }

    fn current_shadow(&self) -> Option<Shadow> {
        if let Some((rgb, alpha, blur, dy)) = self.state.custom {
            return Some(Shadow {
                color: self.resolved(css(rgb, alpha)),
                blur,
                dx: 0.0,
                dy,
            });
        }
        let (alpha, blur, dy) = match self.state.shadow {
            0 => return None,
            1 => (0.34, 9.0, 3.0),
            _ => (0.42, 26.0, 8.0),
        };
        Some(Shadow {
            color: self.resolved(css(self.shadow_rgb, alpha)),
            blur,
            dx: 0.0,
            dy,
        })
    }

    /// Fill with the current shadow level.
    pub fn fill(&mut self, path: &Arc<Path>, color: Rgba) {
        self.fill_rule(path, color, FillRule::NonZero);
    }

    pub fn fill_rule(&mut self, path: &Arc<Path>, color: Rgba, rule: FillRule) {
        let color = self.resolved(color);
        if color.a <= 0.0 {
            return;
        }
        self.list.ops.push(Op::Fill {
            path: path.clone(),
            xf: self.state.xf,
            color,
            rule,
            shadow: self.current_shadow(),
            clip: self.state.clip,
        });
    }

    /// The prototype's `fill(path, col, lv)`: set the shadow level, then fill.
    pub fn fill_lv(&mut self, path: &Arc<Path>, color: Rgba, level: u8) {
        self.shadow(level);
        self.fill(path, color);
    }

    /// Fill a path built just for this frame.
    pub fn fill_new(&mut self, path: Path, color: Rgba, level: u8) {
        self.fill_lv(&Arc::new(path), color, level);
    }

    pub fn fill_rect(&mut self, x: f64, y: f64, w: f64, h: f64, color: Rgba) {
        let mut p = Path::new();
        p.rect(x, y, w, h);
        self.fill(&Arc::new(p), color);
    }

    pub fn stroke(&mut self, path: Path, color: Rgba, width: f64) {
        let color = self.resolved(color);
        self.list.ops.push(Op::Stroke {
            path: Arc::new(path),
            xf: self.state.xf,
            color,
            width: width as f32,
            clip: self.state.clip,
        });
    }

    pub fn grain(&mut self, alpha: f32) {
        self.list.ops.push(Op::Grain { alpha });
    }

    /// The prototype's `layer(f, fn, Z)`: parallax depth `f` around (540, 1350).
    pub fn layer(&mut self, f: f64, z: f64, cam_x: f64, body: impl FnOnce(&mut Painter)) {
        self.save();
        let sc = 1.0 + z * f;
        self.translate(540.0, 1350.0);
        self.scale(sc, sc);
        self.translate(-540.0 - cam_x * f, -1350.0);
        body(self);
        self.restore();
    }

    /// Run `body` with a local translate and rotate (the studio's `T`).
    pub fn at(&mut self, x: f64, y: f64, rot: f64, body: impl FnOnce(&mut Painter)) {
        self.save();
        self.translate(x, y);
        self.rotate(rot);
        body(self);
        self.restore();
    }

    pub fn finish(self) -> DrawList {
        assert!(self.stack.is_empty(), "unbalanced save/restore");
        self.list
    }
}
