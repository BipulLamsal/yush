//! Mood palettes (spot inks) and blending, matching the prototype: moods
//! blend in OKLCh (short hue arc); `ink` flips over the middle 20% of a blend.

use yush_timeline::yush_script::Mood;

pub type Rgb = [f64; 3];

/// A colour as the canvas sees it: whole-number sRGB channels plus alpha.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: f32,
}

/// The prototype's `css(c, a)`: channels truncate to integers, like `c|0`.
pub fn css(c: Rgb, a: f64) -> Rgba {
    let ch = |v: f64| v.clamp(0.0, 255.0) as u8;
    Rgba {
        r: ch(c[0]),
        g: ch(c[1]),
        b: ch(c[2]),
        a: a.clamp(0.0, 1.0) as f32,
    }
}

pub fn mix(a: Rgb, b: Rgb, u: f64) -> Rgb {
    [
        a[0] + (b[0] - a[0]) * u,
        a[1] + (b[1] - a[1]) * u,
        a[2] + (b[2] - a[2]) * u,
    ]
}

pub const BLACK: Rgb = [0.0, 0.0, 0.0];
pub const WHITE: Rgb = [255.0, 255.0, 255.0];

/// Colour roles and scalar levels for one moment.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Palette {
    pub sky_a: Rgb,
    pub sky_b: Rgb,
    pub far: Rgb,
    pub mid: Rgb,
    pub near: Rgb,
    pub front: Rgb,
    pub snow: Rgb,
    pub accent: Rgb,
    pub accent2: Rgb,
    pub light: Rgb,
    pub ink: Rgb,
    pub sun: Rgb,
    pub stars: f64,
    pub moon: f64,
    pub lit: f64,
}

/// Roles props can be coloured with by name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Accent,
    Accent2,
    Ink,
}

impl Palette {
    pub fn role(&self, r: Role) -> Rgb {
        match r {
            Role::Accent => self.accent,
            Role::Accent2 => self.accent2,
            Role::Ink => self.ink,
        }
    }

    fn map(
        &self,
        other: &Palette,
        f: impl Fn(&str, Rgb, Rgb) -> Rgb,
        s: impl Fn(f64, f64) -> f64,
    ) -> Palette {
        Palette {
            sky_a: f("skyA", self.sky_a, other.sky_a),
            sky_b: f("skyB", self.sky_b, other.sky_b),
            far: f("far", self.far, other.far),
            mid: f("mid", self.mid, other.mid),
            near: f("near", self.near, other.near),
            front: f("front", self.front, other.front),
            snow: f("snow", self.snow, other.snow),
            accent: f("accent", self.accent, other.accent),
            accent2: f("accent2", self.accent2, other.accent2),
            light: f("light", self.light, other.light),
            ink: f("ink", self.ink, other.ink),
            sun: f("sun", self.sun, other.sun),
            stars: s(self.stars, other.stars),
            moon: s(self.moon, other.moon),
            lit: s(self.lit, other.lit),
        }
    }

    fn colors(&self, f: impl Fn(Rgb) -> Rgb) -> Palette {
        self.map(self, |_, a, _| f(a), |a, _| a)
    }
}

fn hex(h: &str) -> Rgb {
    let v = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).expect("palette hex") as f64;
    [v(1), v(3), v(5)]
}

#[allow(clippy::too_many_arguments)]
fn pal(c: [&str; 12], stars: f64, moon: f64, lit: f64) -> Palette {
    Palette {
        sky_a: hex(c[0]),
        sky_b: hex(c[1]),
        far: hex(c[2]),
        mid: hex(c[3]),
        near: hex(c[4]),
        front: hex(c[5]),
        snow: hex(c[6]),
        accent: hex(c[7]),
        accent2: hex(c[8]),
        light: hex(c[9]),
        ink: hex(c[10]),
        sun: hex(c[11]),
        stars,
        moon,
        lit,
    }
}

/// The spot-ink palette of a mood, in sRGB.
pub fn mood_palette(m: Mood) -> Palette {
    match m {
        Mood::Night => pal(
            [
                "#101338", "#2c3477", "#3a4286", "#2a2f6b", "#1d2152", "#12143a", "#b9c2ea",
                "#e8574a", "#f2b33d", "#ffc85c", "#f7f0e3", "#fff0c2",
            ],
            1.0,
            1.0,
            1.0,
        ),
        Mood::Dawn => pal(
            [
                "#3b3d7e", "#ffb08c", "#a493c4", "#77699f", "#514a85", "#2f2a5e", "#fff3ea",
                "#ff6f5e", "#ffd27a", "#ffd98a", "#fffaf0", "#ffe2a8",
            ],
            0.25,
            0.2,
            0.7,
        ),
        Mood::Dusk => pal(
            [
                "#251f4f", "#e07f9b", "#93638f", "#644579", "#42305f", "#231b3e", "#f6dce6",
                "#ff7a59", "#ffc06b", "#ffcf73", "#fff2f0", "#ffd1a1",
            ],
            0.4,
            0.35,
            0.95,
        ),
        Mood::Day => pal(
            [
                "#5bbad6", "#dff1e8", "#9fd3c6", "#5aa896", "#36806f", "#1f544b", "#ffffff",
                "#f0643c", "#ffc53d", "#ffe7a3", "#13283a", "#fff3c4",
            ],
            0.0,
            0.0,
            0.2,
        ),
        Mood::Sunset => pal(
            [
                "#47205a", "#ff8f4f", "#c86460", "#8e3f5f", "#5d2a50", "#2f1637", "#ffe3cf",
                "#ffd166", "#ff5d73", "#ffd36e", "#fff5e3", "#ffe18c",
            ],
            0.15,
            0.0,
            0.85,
        ),
    }
}

fn to_lin(c: f64) -> f64 {
    let c = c / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn to_srgb(c: f64) -> f64 {
    let v = if c <= 0.003_130_8 {
        12.92 * c
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    };
    255.0 * v.clamp(0.0, 1.0)
}

pub fn oklab(rgb: Rgb) -> Rgb {
    let [r, g, b] = rgb.map(to_lin);
    let l = (0.412_221_470_8 * r + 0.536_332_536_3 * g + 0.051_445_992_9 * b).cbrt();
    let m = (0.211_903_498_2 * r + 0.680_699_545_1 * g + 0.107_396_956_6 * b).cbrt();
    let s = (0.088_302_461_9 * r + 0.281_718_837_6 * g + 0.629_978_700_5 * b).cbrt();
    [
        0.210_454_255_3 * l + 0.793_617_785_0 * m - 0.004_072_046_8 * s,
        1.977_998_495_1 * l - 2.428_592_205_0 * m + 0.450_593_709_9 * s,
        0.025_904_037_1 * l + 0.782_771_766_2 * m - 0.808_675_766_0 * s,
    ]
}

pub fn srgb(lab: Rgb) -> Rgb {
    let [ll, aa, bb] = lab;
    let l = (ll + 0.396_337_777_4 * aa + 0.215_803_757_3 * bb).powi(3);
    let m = (ll - 0.105_561_345_8 * aa - 0.063_854_172_8 * bb).powi(3);
    let s = (ll - 0.089_484_177_5 * aa - 1.291_485_548_0 * bb).powi(3);
    [
        to_srgb(4.076_741_662_1 * l - 3.307_711_591_3 * m + 0.230_969_929_2 * s),
        to_srgb(-1.268_438_004_6 * l + 2.609_757_401_1 * m - 0.341_319_396_5 * s),
        to_srgb(-0.004_196_086_3 * l - 0.703_418_614_7 * m + 1.707_614_701_0 * s),
    ]
}

/// Blend two OKLab colours through OKLCh.
fn mix_lab(a: Rgb, b: Rgb, u: f64) -> Rgb {
    let (ca, cb) = (a[1].hypot(a[2]), b[1].hypot(b[2]));
    if ca < 0.02 || cb < 0.02 {
        return mix(a, b, u);
    }
    let (ha, hb) = (a[2].atan2(a[1]), b[2].atan2(b[1]));
    let mut d = hb - ha;
    if d > std::f64::consts::PI {
        d -= 2.0 * std::f64::consts::PI;
    }
    if d < -std::f64::consts::PI {
        d += 2.0 * std::f64::consts::PI;
    }
    let h = ha + d * u;
    let c = ca + (cb - ca) * u;
    [a[0] + (b[0] - a[0]) * u, c * h.cos(), c * h.sin()]
}

/// A palette held in OKLab for blending.
#[derive(Debug, Clone, Copy)]
pub struct LabPalette(Palette);

impl LabPalette {
    pub fn of(m: Mood) -> Self {
        LabPalette(mood_palette(m).colors(oklab))
    }

    pub fn blend(&self, other: &LabPalette, u: f64) -> LabPalette {
        LabPalette(self.0.map(
            &other.0,
            |k, a, b| {
                mix_lab(
                    a,
                    b,
                    if k == "ink" {
                        ((u - 0.4) / 0.2).clamp(0.0, 1.0)
                    } else {
                        u
                    },
                )
            },
            |a, b| a + (b - a) * u,
        ))
    }

    pub fn to_srgb(&self) -> Palette {
        self.0.colors(srgb)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn oklab_round_trip() {
        for m in Mood::all() {
            let p = mood_palette(m);
            let back = LabPalette::of(m).to_srgb();
            for (a, b) in [
                (p.sky_a, back.sky_a),
                (p.ink, back.ink),
                (p.accent2, back.accent2),
            ] {
                for i in 0..3 {
                    // The 10-digit OKLab constants round-trip to ~3e-5, same as the prototype.
                    assert!((a[i] - b[i]).abs() < 1e-4, "{m}: {a:?} vs {b:?}");
                }
            }
        }
    }

    #[test]
    fn css_truncates_like_javascript() {
        assert_eq!(
            css([254.99, 10.5, 0.2], 0.5),
            Rgba {
                r: 254,
                g: 10,
                b: 0,
                a: 0.5
            }
        );
    }
}
