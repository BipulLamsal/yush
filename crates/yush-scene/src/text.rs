//! Kinetic type: fonts, text layout, and drawing `say` lines and `count`
//! odometers, ported from the prototype's `layText`, `drawText` and
//! `drawCount`.
//!
//! Glyphs are drawn as vector paths, so they stretch, cast shadows and clip
//! exactly like every other shape. Words are shaped with rustybuzz (kerning
//! on, like Chromium's canvas), and widths are rounded to f32 the way canvas
//! `measureText` returns them, so line breaks land where the prototype's do.

use crate::color::{BLACK, Palette, Rgb, WHITE, css, mix};
use crate::draw::Painter;
use crate::path::Path;
use crate::{WIDTH, clamp01, ease, lerp};
use rustybuzz::ttf_parser::{GlyphId, OutlineBuilder};
use std::collections::HashMap;
use std::sync::Arc;
use yush_timeline::{TextBlock, Timeline};

/// The display font cut at five widths (Anek Latin ExtraBold, OFL).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Font {
    W75,
    W81,
    W88,
    W94,
    W100,
}

impl Font {
    /// Width axis value and font, narrowest first: the prototype's `WIDTHS`.
    const WIDTHS: [(f64, Font); 5] = [
        (75.0, Font::W75),
        (81.25, Font::W81),
        (87.5, Font::W88),
        (93.75, Font::W94),
        (100.0, Font::W100),
    ];

    fn data(self) -> &'static [u8] {
        match self {
            Font::W75 => include_bytes!("../../../assets/fonts/Anek75.ttf"),
            Font::W81 => include_bytes!("../../../assets/fonts/Anek81.ttf"),
            Font::W88 => include_bytes!("../../../assets/fonts/Anek88.ttf"),
            Font::W94 => include_bytes!("../../../assets/fonts/Anek94.ttf"),
            Font::W100 => include_bytes!("../../../assets/fonts/Anek100.ttf"),
        }
    }

    /// The instance closest to width `wd` (first wins a tie).
    fn nearest(wd: f64) -> Font {
        let mut best = Font::WIDTHS[0];
        for c in Font::WIDTHS {
            if (c.0 - wd).abs() < (best.0 - wd).abs() {
                best = c;
            }
        }
        best.1
    }
}

/// The size Chromium actually uses for a font: CSS px truncated to 1/64
/// (FreeType's 26.6 fixed point). 193.2 px measures and draws as 193.1875.
fn font_px(size: f64) -> f64 {
    (size * 64.0).floor() / 64.0
}

/// A shaped run of glyphs in font units.
#[derive(Debug, Clone)]
struct Run {
    /// Glyph outline (font units, y down) and its pen x position.
    glyphs: Vec<(Arc<Path>, f64)>,
    advance: f64,
    upem: f64,
}

impl Run {
    /// Width at `size` px, rounded like canvas `measureText`.
    fn width(&self, size: f64) -> f64 {
        (self.advance * font_px(size) / self.upem) as f32 as f64
    }

    /// Fill the run with its pen at the origin of the current transform.
    fn fill(&self, g: &mut Painter, size: f64, color: crate::color::Rgba) {
        let k = font_px(size) / self.upem;
        for (path, x) in &self.glyphs {
            g.save();
            g.translate(x * k, 0.0);
            g.scale(k, k);
            g.fill(path, color);
            g.restore();
        }
    }
}

struct PathSink(Path);

impl OutlineBuilder for PathSink {
    fn move_to(&mut self, x: f32, y: f32) {
        self.0.move_to(x as f64, -y as f64);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.0.line_to(x as f64, -y as f64);
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        self.0.quad_to(x1 as f64, -y1 as f64, x as f64, -y as f64);
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.0.cubic_to(
            [x1 as f64, -y1 as f64],
            [x2 as f64, -y2 as f64],
            [x as f64, -y as f64],
        );
    }
    fn close(&mut self) {
        self.0.close();
    }
}

/// Shapes text and keeps one outline per glyph, shared by every use.
struct Shaper {
    faces: HashMap<Font, rustybuzz::Face<'static>>,
    glyphs: HashMap<(Font, u16), Arc<Path>>,
}

impl Shaper {
    fn new() -> Self {
        let faces = Font::WIDTHS
            .iter()
            .map(|&(_, f)| {
                (
                    f,
                    rustybuzz::Face::from_slice(f.data(), 0).expect("bundled font parses"),
                )
            })
            .collect();
        Shaper {
            faces,
            glyphs: HashMap::new(),
        }
    }

    fn shape(&mut self, s: &str, font: Font) -> Run {
        let face = &self.faces[&font];
        let mut buf = rustybuzz::UnicodeBuffer::new();
        buf.push_str(s);
        let out = rustybuzz::shape(face, &[], buf);
        let mut pen = 0.0;
        let mut glyphs = Vec::new();
        for (info, pos) in out.glyph_infos().iter().zip(out.glyph_positions()) {
            let gid = info.glyph_id as u16;
            let path = self
                .glyphs
                .entry((font, gid))
                .or_insert_with(|| {
                    let mut sink = PathSink(Path::new());
                    face.outline_glyph(GlyphId(gid), &mut sink);
                    Arc::new(sink.0)
                })
                .clone();
            if !path.cmds.is_empty() {
                glyphs.push((path, pen + pos.x_offset as f64));
            }
            pen += pos.x_advance as f64;
        }
        Run {
            glyphs,
            advance: pen,
            upem: face.units_per_em() as f64,
        }
    }
}

/// One word placed by the layout, with a shaped run per width instance.
#[derive(Debug, Clone)]
pub struct PlacedWord {
    pub word: String,
    /// Width at full stretch (Anek 100) and fully condensed (Anek 75).
    pub ww: f64,
    pub w75: f64,
    pub x: f64,
    pub y: f64,
    pub line: usize,
    runs: [Run; 5],
}

/// A laid-out block of words: a `say` line or a count's label.
#[derive(Debug, Clone)]
pub struct Block {
    pub size: f64,
    pub lh: f64,
    pub lines: usize,
    pub words: Vec<PlacedWord>,
    pub t0: f64,
    pub t_end: f64,
}

struct Slot {
    size: f64,
    x: f64,
    max_w: f64,
    bottom: f64,
    max_h: f64,
    center: bool,
}

const SAY: Slot = Slot {
    size: 210.0,
    x: 80.0,
    max_w: 920.0,
    bottom: 900.0,
    max_h: 660.0,
    center: false,
};
const LABEL: Slot = Slot {
    size: 136.0,
    x: 540.0,
    max_w: 920.0,
    bottom: 1160.0,
    max_h: 280.0,
    center: true,
};

/// Wrap to the slot width; shrink by 8% steps until the block fits both
/// width and height (down to 48 px). The prototype's `layText`.
fn lay_text(sh: &mut Shaper, words: &[String], o: &Slot, t0: f64, t_end: f64) -> Block {
    let runs: Vec<[Run; 5]> = words
        .iter()
        .map(|w| Font::WIDTHS.map(|(_, f)| sh.shape(w, f)))
        .collect();
    let space = sh.shape(" ", Font::W100);
    let mut size = o.size;
    loop {
        let sp = space.width(size) * 0.85;
        let lh = size * 0.96;
        // (word index, ww, w75) per line
        let mut lines: Vec<Vec<(usize, f64, f64)>> = vec![vec![]];
        let mut lw = 0.0;
        for (i, r) in runs.iter().enumerate() {
            let ww = r[4].width(size);
            if !lines.last().unwrap().is_empty() && lw + sp + ww > o.max_w {
                lines.push(vec![]);
                lw = 0.0;
            }
            let line = lines.last_mut().unwrap();
            line.push((i, ww, r[0].width(size)));
            lw += if line.len() > 1 { sp } else { 0.0 } + ww;
        }
        let line_w = |l: &[(usize, f64, f64)]| {
            l.iter().map(|q| q.1).sum::<f64>() + sp * (l.len() as f64 - 1.0)
        };
        let widest = lines.iter().map(|l| line_w(l)).fold(f64::MIN, f64::max);
        if (widest > o.max_w || lines.len() as f64 * lh > o.max_h) && size > 48.0 {
            size *= 0.92;
            continue;
        }
        let y0 = o.bottom - lines.len() as f64 * lh;
        let mut placed = Vec::new();
        for (li, l) in lines.iter().enumerate() {
            let tw = line_w(l);
            let mut x = if o.center { o.x - tw / 2.0 } else { o.x };
            for &(i, ww, w75) in l {
                placed.push(PlacedWord {
                    word: words[i].clone(),
                    ww,
                    w75,
                    x,
                    y: y0 + (li + 1) as f64 * lh - size * 0.2,
                    line: li,
                    runs: runs[i].clone(),
                });
                x += ww + sp;
            }
        }
        return Block {
            size,
            lh,
            lines: lines.len(),
            words: placed,
            t0,
            t_end,
        };
    }
}

/// A count block with its digits shaped.
#[derive(Debug, Clone)]
pub struct Count {
    pub from: f64,
    pub to: f64,
    pub t0: f64,
    pub len: f64,
    pub t_end: f64,
    pub label: Option<Block>,
}

/// Every text block of a story, laid out once.
pub struct Texts {
    pub says: Vec<Block>,
    pub counts: Vec<Count>,
    /// Digits 0-9 in Anek 88 (the count face).
    digits: Vec<Run>,
}

impl Texts {
    pub fn new(tl: &Timeline) -> Self {
        let mut sh = Shaper::new();
        let end = |t: Option<f64>| t.unwrap_or(tl.duration + 5.0);
        let (mut says, mut counts) = (Vec::new(), Vec::new());
        for b in &tl.texts {
            match b {
                TextBlock::Say {
                    words, t0, t_end, ..
                } => says.push(lay_text(&mut sh, words, &SAY, *t0, end(*t_end))),
                TextBlock::Count {
                    from,
                    to,
                    label,
                    t0,
                    len,
                    t_end,
                    label_t0,
                    ..
                } => {
                    let label = label.as_ref().zip(*label_t0).map(|(s, lt0)| {
                        let words: Vec<String> = s.split_whitespace().map(str::to_string).collect();
                        lay_text(&mut sh, &words, &LABEL, lt0, end(*t_end))
                    });
                    counts.push(Count {
                        from: *from,
                        to: *to,
                        t0: *t0,
                        len: *len,
                        t_end: end(*t_end),
                        label,
                    });
                }
            }
        }
        let digits = (0..10)
            .map(|d| sh.shape(&d.to_string(), Font::W88))
            .collect();
        Texts {
            says,
            counts,
            digits,
        }
    }

    /// All blocks drawn after the world: `say` lines and count labels, in
    /// timeline order.
    pub fn front_blocks(&self, tl: &Timeline) -> Vec<&Block> {
        let (mut s, mut c) = (self.says.iter(), self.counts.iter());
        let mut out = Vec::new();
        for b in &tl.texts {
            match b {
                TextBlock::Say { .. } => out.extend(s.next()),
                TextBlock::Count { .. } => {
                    if let Some(l) = c.next().and_then(|c| c.label.as_ref()) {
                        out.push(l);
                    }
                }
            }
        }
        out
    }
}

fn eout(x: f64) -> f64 {
    1.0 - (1.0 - x).powi(3)
}

/// The count's easing: fast start, slow landing.
fn cnt(p: f64) -> f64 {
    1.0 - (1.0 - p).powf(2.2)
}

fn lum(c: Rgb) -> f64 {
    (0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]) / 255.0
}

/// The paper layer behind the letters: dark under light ink, light under dark.
fn back_of(p: &Palette) -> Rgb {
    if lum(p.ink) > 0.5 {
        mix(p.front, BLACK, 0.45)
    } else {
        mix(p.sky_b, WHITE, 0.7)
    }
}

/// One word, left edge fixed, growing from condensed to normal width.
fn stretch_word(g: &mut Painter, o: &PlacedWord, size: f64, u: f64, color: crate::color::Rgba) {
    let target = lerp(o.w75, o.ww, u);
    let font = Font::nearest(lerp(75.0, 100.0, u));
    let run = &o.runs[Font::WIDTHS.iter().position(|c| c.1 == font).unwrap()];
    let nat = run.width(size);
    g.save();
    g.translate(o.x, 0.0);
    g.scale(target / if nat == 0.0 { 1.0 } else { nat }, 1.0);
    run.fill(g, size, color);
    g.restore();
}

/// A `say` block (or a count label) at time `t`: words rise from behind a
/// masked edge one by one, then lines lift away before the next block.
pub fn draw_block(g: &mut Painter, e: &Block, t: f64, p: &Palette) {
    if t < e.t0 || t > e.t_end {
        return;
    }
    let (ink, back) = (css(p.ink, 1.0), css(back_of(p), 1.0));
    for l in 0..e.lines {
        let ws: Vec<(usize, &PlacedWord)> = e
            .words
            .iter()
            .enumerate()
            .filter(|(_, o)| o.line == l)
            .collect();
        let Some(&(_, first)) = ws.first() else {
            continue;
        };
        let y = first.y;
        let q = ease(clamp01((t - (e.t_end - 0.38) - l as f64 * 0.05) / 0.3));
        g.save();
        let mut clip = Path::new();
        clip.rect(-50.0, y - e.size * 0.98, WIDTH + 100.0, e.size * 1.3);
        g.clip(clip, crate::FillRule::NonZero);
        for (i, o) in ws {
            let pr = clamp01((t - e.t0 - i as f64 * 0.13) / 0.45);
            if pr <= 0.0 {
                continue;
            }
            let u = eout(pr);
            let off = (e.size * 0.045).max(5.0);
            g.save();
            g.translate(0.0, y + (1.0 - u) * e.lh * 1.05 - q * e.lh * 1.2);
            g.rotate((1.0 - u) * 0.05);
            g.shadow_custom(mix(p.front, BLACK, 0.6), 0.35, 14.0, 10.0);
            g.save();
            g.translate(off * 0.35, off);
            stretch_word(g, o, e.size, u, back);
            g.restore();
            g.shadow(0);
            stretch_word(g, o, e.size, u, ink);
            g.restore();
        }
        g.restore();
    }
}

/// The odometer: each column rolls continuously; higher columns roll only
/// while the one below carries. Blurs into a smear at speed, bumps on landing.
pub fn draw_count(g: &mut Painter, texts: &Texts, e: &Count, t: f64, p: &Palette) {
    if t < e.t0 || t > e.t_end {
        return;
    }
    let pr = clamp01((t - e.t0) / e.len);
    let landed = pr >= 1.0;
    let v = if landed {
        e.to
    } else {
        lerp(e.from, e.to, cnt(pr))
    };
    let n = format!("{}", (e.from.abs().max(e.to.abs()) + 0.5).floor() as i64).len();
    let digit_w = |size: f64| {
        texts
            .digits
            .iter()
            .map(|r| r.width(size))
            .fold(0.0, f64::max)
    };
    let mut size = 560.0;
    let dw0 = digit_w(size);
    if dw0 * n as f64 > 960.0 {
        size *= 960.0 / (dw0 * n as f64);
    }
    let dw = digit_w(size);
    let base = 900.0;
    let dh = size * 0.86;
    let inq = eout(clamp01((t - e.t0) / 0.35));
    let q = ease(clamp01((t - (e.t_end - 0.4)) / 0.4));
    let bump = if landed {
        1.0 + 0.07 * (-(t - e.t0 - e.len) * 7.0).exp()
    } else {
        1.0
    };
    let back = css(back_of(p), 1.0);
    let x0 = 540.0 - dw * n as f64 / 2.0;
    g.save();
    g.translate(540.0, base - size * 0.35);
    g.scale(bump, bump);
    g.translate(-540.0, -(base - size * 0.35));
    let mut clip = Path::new();
    clip.rect(-100.0, base - size * 0.82, WIDTH + 200.0, size * 0.98);
    g.clip(clip, crate::FillRule::NonZero);
    g.shadow_custom(mix(p.front, BLACK, 0.5), 0.35, 18.0, 10.0);
    let front = css(p.accent2, 1.0);
    let y_off = (1.0 - inq) * size - q * size * 1.1;
    let av = v.abs();
    let dv = (lerp(e.from, e.to, cnt((pr + 0.01).min(1.0))) - v).abs() / (e.len * 0.01);
    for k in 0..n {
        let pk = 10f64.powi(k as i32);
        let pos_k = if k == 0 {
            av
        } else {
            (av / pk).floor() + clamp01(av % pk - (pk - 1.0))
        };
        let show = k == 0 || av >= pk - 1.0 || landed && e.to.abs() >= pk;
        if !show {
            continue;
        }
        let lead = if k == 0 {
            1.0
        } else {
            clamp01(av - (pk - 1.0))
        };
        let cx = x0 + dw * (n - 1 - k) as f64 + dw / 2.0;
        let d0 = pos_k.floor() as usize % 10;
        let fr = pos_k - pos_k.floor();
        let spd = dv / pk;
        let off = size * 0.03;
        let draw = |g: &mut Painter, dd: usize, oy: f64, a: f64| {
            let run = &texts.digits[dd % 10];
            let x = cx - run.width(size) / 2.0;
            g.set_alpha(lead * a);
            g.save();
            g.translate(x + off * 0.35, base + y_off + oy + off);
            run.fill(g, size, back);
            g.restore();
            g.save();
            g.translate(x, base + y_off + oy);
            run.fill(g, size, front);
            g.restore();
        };
        if spd > 6.0 && !landed {
            draw(g, d0, -fr * dh, 0.5);
            draw(g, d0 + 1, (1.0 - fr) * dh, 0.5);
            draw(g, d0 + 5, -fr * dh * 0.5, 0.25);
        } else {
            draw(g, d0, fr * dh, 1.0);
            if fr > 0.001 {
                draw(g, d0 + 1, (fr - 1.0) * dh, 1.0);
            }
        }
    }
    g.set_alpha(1.0);
    g.restore();
}
