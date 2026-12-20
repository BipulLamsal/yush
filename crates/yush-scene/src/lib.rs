//! Scene state as a pure function of time: palettes and colour roles, mood
//! blending, layers with parallax, and the four procedural worlds. Produces a
//! [`DrawList`] per frame; the renderer turns that into pixels.
//!
//! Geometry and motion are ported from `reference/yush-prototype.html`, with
//! the same seeded randomness, so frames match the prototype's goldens.

pub mod color;
pub mod draw;
pub mod path;
mod rng;
mod sky;
pub mod text;
mod worlds;

pub use draw::{Affine, Clip, DrawList, FillRule, Op, Painter, Shadow};

use color::{LabPalette, Palette, mix};
use yush_timeline::yush_script::{Camera, Lights, Sun, World};
use yush_timeline::{Cue, CueKind, Timeline};

/// Canvas size in logical pixels.
pub const WIDTH: f64 = 1080.0;
pub const HEIGHT: f64 = 1920.0;

pub(crate) fn clamp01(x: f64) -> f64 {
    x.clamp(0.0, 1.0)
}

pub(crate) fn lerp(a: f64, b: f64, u: f64) -> f64 {
    a + (b - a) * u
}

/// Cubic ease in-out, the prototype's `ease`.
pub(crate) fn ease(x: f64) -> f64 {
    if x < 0.5 {
        4.0 * x * x * x
    } else {
        1.0 - (-2.0 * x + 2.0).powi(3) / 2.0
    }
}

/// Something in a world that the `lights` command switches: a window or a bulb.
#[derive(Debug, Clone, PartialEq)]
pub struct Light {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    /// Seeded 0–1: when this light switches within a lights change.
    pub r: f64,
    /// Seeded 0–1: warmth, and whether it takes part in a flicker (< 0.45).
    pub f: f64,
    pub i: usize,
    pub bulb: bool,
}

/// What to include in a frame.
#[derive(Debug, Clone, Copy)]
pub struct FrameOptions {
    pub text: bool,
    pub grain: bool,
}

impl Default for FrameOptions {
    fn default() -> Self {
        FrameOptions {
            text: true,
            grain: true,
        }
    }
}

/// Time-dependent state shared by every world.
pub struct State<'a> {
    pub tl: &'a Timeline,
}

impl State<'_> {
    pub fn palette(&self, t: f64) -> Palette {
        let mut p = LabPalette::of(self.tl.start_mood);
        for m in &self.tl.moods {
            if t < m.t0 {
                break;
            }
            p = p.blend(&LabPalette::of(m.mood), ease(clamp01((t - m.t0) / m.len)));
        }
        p.to_srgb()
    }

    /// 0 = sun below the horizon, 1 = high in the sky.
    pub fn sun(&self, t: f64) -> f64 {
        let mut s = 0.0;
        for e in &self.tl.suns {
            if t < e.t0 {
                break;
            }
            s = lerp(
                s,
                if e.motion == Sun::Rise { 1.0 } else { 0.0 },
                ease(clamp01((t - e.t0) / e.len)),
            );
        }
        s
    }

    /// 0 = camera out, 1 = pushed in.
    pub fn camera(&self, t: f64) -> f64 {
        let mut z = 0.0;
        for e in &self.tl.cameras {
            if t < e.t0 {
                break;
            }
            z = lerp(
                z,
                if e.motion == Camera::Push { 1.0 } else { 0.0 },
                ease(clamp01((t - e.t0) / e.len)),
            );
        }
        z
    }

    /// How lit one light is, 0–1.
    pub fn light(&self, w: &Light, t: f64) -> f64 {
        let mut on: f64 = 0.0;
        for e in &self.tl.lights {
            if t < e.t0 {
                break;
            }
            match e.mode {
                Lights::On => {
                    let ts = e.t0 + w.r * e.len;
                    if t >= ts {
                        on = on.max(clamp01((t - ts) / 0.12));
                    }
                }
                Lights::Off => {
                    let ts = e.t0 + w.r * e.len * 0.5;
                    if t >= ts {
                        on *= 1.0 - clamp01((t - ts) / 0.15);
                    }
                }
                Lights::Flicker => {
                    if t < e.t0 + e.len && w.f < 0.45 {
                        let k = ((t - e.t0) * 15.0 + w.i as f64 * 3.1).floor() as i64;
                        // JavaScript: ((k*2654435761 + i*97) >>> 0) % 5 < 2
                        let v = (k * 2_654_435_761 + w.i as i64 * 97).rem_euclid(1 << 32);
                        if v % 5 < 2 {
                            on *= 0.08;
                        }
                    }
                }
            }
        }
        on
    }
}

/// A compiled story ready to draw at any time.
pub struct Scene {
    tl: Timeline,
    world: worlds::Built,
    texts: text::Texts,
}

impl Scene {
    pub fn new(tl: Timeline) -> Self {
        let world = worlds::build(tl.world);
        let texts = text::Texts::new(&tl);
        Scene { tl, world, texts }
    }

    pub fn timeline(&self) -> &Timeline {
        &self.tl
    }

    /// Laid-out text blocks (sizes, line breaks, word positions).
    pub fn texts(&self) -> &text::Texts {
        &self.texts
    }

    pub fn world(&self) -> World {
        self.tl.world
    }

    /// The lights `lights on/off/flicker` switch, for audio click timing.
    pub fn lights(&self) -> &[Light] {
        self.world.lights()
    }

    /// Every sound cue: the timeline's, plus the window clicks of `lights on`
    /// and `lights off`, which depend on this world's windows. Up to 16
    /// clicks per change, spread evenly over the windows' switch times.
    /// Sorted by time; ties keep their order.
    pub fn cues(&self) -> Vec<Cue> {
        let mut cues = self.tl.cues.clone();
        for e in &self.tl.lights {
            let on = match e.mode {
                Lights::On => true,
                Lights::Off => false,
                Lights::Flicker => continue,
            };
            let mut ws: Vec<f64> = self
                .lights()
                .iter()
                .map(|w| e.t0 + if on { w.r * e.len } else { w.r * e.len * 0.5 })
                .collect();
            ws.sort_by(f64::total_cmp);
            let every = ws.len().div_ceil(16);
            for (i, &t) in ws.iter().enumerate() {
                if i % every == 0 {
                    cues.push(Cue::new(
                        t,
                        CueKind::Click,
                        Some(if on { 1.0 } else { 0.6 }),
                    ));
                }
            }
        }
        cues.sort_by(|a, b| a.t.total_cmp(&b.t));
        cues
    }

    /// The draw list for time `t` (seconds). Pure: same input, same output.
    pub fn frame(&self, t: f64, opts: FrameOptions) -> DrawList {
        let st = State { tl: &self.tl };
        let p = st.palette(t);
        let z = st.camera(t) * 0.08 + 0.012 * (t * 0.35).sin();
        let cam_x = 26.0 * (t * 0.22).sin();
        let mut painter = Painter::new(mix(p.front, color::BLACK, 0.55));
        let ctx = worlds::Ctx {
            p: &p,
            t,
            z,
            cam_x,
            st: &st,
            texts: opts.text.then_some(&self.texts),
        };
        self.world.draw(&mut painter, &ctx);
        if opts.text {
            for b in self.texts.front_blocks(&self.tl) {
                text::draw_block(&mut painter, b, t, &p);
            }
        }
        painter.shadow(0);
        if opts.grain {
            painter.grain(0.55);
        }
        painter.finish()
    }
}

/// The paper grain tile (256x256 grey levels), the prototype's `GRAIN`.
pub fn grain_tile() -> Vec<u8> {
    let mut r = rng::Rng::new(99);
    (0..256 * 256)
        .map(|_| {
            let mut v = 118.0 + r.next() * 20.0;
            if r.next() < 0.03 {
                v += r.next() * 50.0;
            }
            // Uint8ClampedArray rounds half to even.
            v.round_ties_even().clamp(0.0, 255.0) as u8
        })
        .collect()
}
