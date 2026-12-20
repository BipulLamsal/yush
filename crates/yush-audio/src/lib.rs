//! Sound for a story: each cue's sound effect and the mood drone, synthesized
//! and mixed offline to 48 kHz. A port of the prototype's Web Audio graphs:
//! oscillators and looped noise through biquad filters into gain envelopes,
//! with Web Audio's own parameter automation (exponential ramps, set-target
//! curves) and filter formulas, so the mix sounds like the browser's.
//!
//! Randomness (the noise buffer, the buzz pattern) is seeded: the same cues
//! always give the same samples.

use std::f64::consts::TAU;
use std::io::{self, Write};
use yush_timeline::yush_script::Mood;
use yush_timeline::{Cue, CueKind};

pub const SAMPLE_RATE: u32 = 48_000;
const SR: f64 = SAMPLE_RATE as f64;
/// The prototype's master gain.
const MASTER: f64 = 0.85;

/// Drone chord per mood (Hz), from `SCRIPT_SPEC.md`.
pub fn chord(m: Mood) -> [f64; 3] {
    match m {
        Mood::Night => [110.0, 164.8, 220.0],
        Mood::Dawn => [123.5, 185.0, 246.9],
        Mood::Dusk => [98.0, 146.8, 196.0],
        Mood::Day => [130.8, 196.0, 261.6],
        Mood::Sunset => [116.5, 174.6, 233.1],
    }
}

/// A small seeded generator (xorshift64*), for noise and the buzz pattern.
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }
    /// Uniform in [0, 1).
    fn next(&mut self) -> f64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        (self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 11) as f64 / (1u64 << 53) as f64
    }
}

#[derive(Debug, Clone, Copy)]
enum Ev {
    Set(f64, f64),
    Ramp(f64, f64),
    Target(f64, f64, f64),
}

/// An AudioParam: a default value plus automation events in time order.
#[derive(Debug, Clone)]
struct Param {
    default: f64,
    events: Vec<Ev>,
}

impl Param {
    fn new(v: f64) -> Self {
        Param {
            default: v,
            events: Vec::new(),
        }
    }
    fn set(mut self, t: f64, v: f64) -> Self {
        self.events.push(Ev::Set(t, v));
        self
    }
    fn ramp(mut self, t: f64, v: f64) -> Self {
        self.events.push(Ev::Ramp(t, v));
        self
    }
    fn target(mut self, t: f64, v: f64, tau: f64) -> Self {
        self.events.push(Ev::Target(t, v, tau));
        self
    }
    fn automated(&self) -> bool {
        !self.events.is_empty()
    }

    /// The value at time `t`, following the Web Audio automation rules.
    fn at(&self, t: f64) -> f64 {
        let mut v = self.default;
        let mut anchor = f64::NEG_INFINITY;
        let mut target: Option<(f64, f64)> = None;
        let cur = |v: f64, anchor: f64, target: Option<(f64, f64)>, x: f64| match target {
            Some((goal, tau)) => goal + (v - goal) * (-(x - anchor) / tau).exp(),
            None => v,
        };
        for &ev in &self.events {
            match ev {
                Ev::Set(te, ve) => {
                    if t < te {
                        return cur(v, anchor, target, t);
                    }
                    (v, anchor, target) = (ve, te, None);
                }
                Ev::Ramp(te, ve) => {
                    if t < te {
                        if anchor.is_finite() && te > anchor && v > 0.0 && ve > 0.0 {
                            return v * (ve / v).powf((t - anchor) / (te - anchor));
                        }
                        return cur(v, anchor, target, t);
                    }
                    (v, anchor, target) = (ve, te, None);
                }
                Ev::Target(te, goal, tau) => {
                    if t < te {
                        return cur(v, anchor, target, t);
                    }
                    v = cur(v, anchor, target, te);
                    anchor = te;
                    target = Some((goal, tau));
                }
            }
        }
        cur(v, anchor, target, t)
    }
}

/// The prototype's `env`: from silence up to `peak` over `a`, then down
/// over `dec`, both exponential.
fn env(t: f64, a: f64, peak: f64, dec: f64) -> Param {
    Param::new(1.0)
        .set(t, 0.0001)
        .ramp(t + a, peak)
        .ramp(t + a + dec, 0.0001)
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Wave {
    Sine,
    Triangle,
    Square,
    Sawtooth,
}

/// PolyBLEP step correction, to keep square and sawtooth from aliasing.
fn blep(phase: f64, dt: f64) -> f64 {
    if phase < dt {
        let x = phase / dt;
        x + x - x * x - 1.0
    } else if phase > 1.0 - dt {
        let x = (phase - 1.0) / dt;
        x * x + x + x + 1.0
    } else {
        0.0
    }
}

enum Source {
    Osc {
        wave: Wave,
        freq: Param,
        phase: f64,
    },
    /// The shared one-second noise buffer, looped from its start.
    Noise {
        pos: usize,
    },
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum FilterKind {
    Lowpass,
    Highpass,
    Bandpass,
}

/// A Web Audio BiquadFilterNode (Audio EQ Cookbook; Q in dB for low and
/// high pass, as the spec defines it).
struct Filter {
    kind: FilterKind,
    freq: Param,
    q: f64,
    coef: [f64; 5],
    z: [f64; 4],
}

impl Filter {
    fn new(kind: FilterKind, freq: Param, q: f64) -> Self {
        let mut f = Filter {
            kind,
            freq,
            q,
            coef: [0.0; 5],
            z: [0.0; 4],
        };
        f.update(0.0);
        f
    }

    fn update(&mut self, t: f64) {
        let f0 = self.freq.at(t).clamp(1.0, SR / 2.0 - 1.0);
        let w0 = TAU * f0 / SR;
        let (s, c) = w0.sin_cos();
        let (b0, b1, b2, a0, a1, a2) = match self.kind {
            FilterKind::Lowpass => {
                let alpha = s / (2.0 * 10f64.powf(self.q / 20.0));
                (
                    (1.0 - c) / 2.0,
                    1.0 - c,
                    (1.0 - c) / 2.0,
                    1.0 + alpha,
                    -2.0 * c,
                    1.0 - alpha,
                )
            }
            FilterKind::Highpass => {
                let alpha = s / (2.0 * 10f64.powf(self.q / 20.0));
                (
                    (1.0 + c) / 2.0,
                    -(1.0 + c),
                    (1.0 + c) / 2.0,
                    1.0 + alpha,
                    -2.0 * c,
                    1.0 - alpha,
                )
            }
            FilterKind::Bandpass => {
                let alpha = s / (2.0 * self.q);
                (alpha, 0.0, -alpha, 1.0 + alpha, -2.0 * c, 1.0 - alpha)
            }
        };
        self.coef = [b0 / a0, b1 / a0, b2 / a0, a1 / a0, a2 / a0];
    }

    fn process(&mut self, x: f64, t: f64) -> f64 {
        if self.freq.automated() {
            self.update(t);
        }
        let [b0, b1, b2, a1, a2] = self.coef;
        let [x1, x2, y1, y2] = self.z;
        let y = b0 * x + b1 * x1 + b2 * x2 - a1 * y1 - a2 * y2;
        self.z = [x, x1, y, y1];
        y
    }
}

/// One source through an optional filter into a gain, playing from `start`
/// until `stop` (seconds).
struct Voice {
    src: Source,
    filter: Option<Filter>,
    gain: Param,
    start: f64,
    stop: f64,
}

/// Builds the voices for a list of cues, the way the prototype's `SFX`
/// functions build their node graphs.
struct Synth {
    voices: Vec<Voice>,
}

impl Synth {
    fn osc(&mut self, wave: Wave, f1: f64, f2: f64, dur: f64, peak: f64, t: f64) {
        let mut freq = Param::new(f1).set(t, f1);
        if f2 > 0.0 {
            freq = freq.ramp(t + dur, f2);
        }
        self.voices.push(Voice {
            src: Source::Osc {
                wave,
                freq,
                phase: 0.0,
            },
            filter: None,
            gain: env(t, 0.006, peak, dur),
            start: t,
            stop: t + dur + 0.05,
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn noise(
        &mut self,
        dur: f64,
        kind: FilterKind,
        f1: f64,
        f2: f64,
        q: f64,
        peak: f64,
        t: f64,
        att: f64,
    ) {
        let mut freq = Param::new(f1).set(t, f1);
        if f2 > 0.0 {
            freq = freq.ramp(t + dur, f2);
        }
        self.voices.push(Voice {
            src: Source::Noise { pos: 0 },
            filter: Some(Filter::new(kind, freq, q)),
            gain: env(t, att, peak, dur),
            start: t,
            stop: t + dur + att + 0.05,
        });
    }

    fn cue(&mut self, c: &Cue, index: usize) {
        use FilterKind::*;
        use Wave::*;
        let t = c.t;
        let p = c.param.unwrap_or(1.0);
        match c.kind {
            CueKind::Pop => {
                self.osc(Sine, 520.0 * p, 240.0 * p, 0.11, 0.22, t);
                self.noise(0.04, Highpass, 3000.0, 0.0, 0.7, 0.05, t, 0.01);
            }
            CueKind::Whoosh => self.noise(0.55, Bandpass, 300.0, 2600.0, 1.1, 0.09, t, 0.2),
            CueKind::Swell => self.noise(1.4, Bandpass, 180.0, 1400.0, 0.9, 0.07 * p, t, 0.7),
            CueKind::Tick => {
                self.osc(Triangle, 780.0 * p, 0.0, 0.05, 0.16, t);
                self.osc(Sine, 1560.0 * p, 0.0, 0.03, 0.05, t);
            }
            CueKind::Thump => {
                self.osc(Sine, 150.0, 42.0, 0.45, 0.55, t);
                self.noise(0.25, Lowpass, 500.0, 120.0, 0.7, 0.18, t, 0.01);
            }
            CueKind::Click => {
                self.noise(0.025, Highpass, 2200.0 * p, 0.0, 0.7, 0.1, t, 0.01);
                self.osc(Square, 2600.0 * p, 0.0, 0.012, 0.03, t);
            }
            CueKind::Thunk => self.osc(Sine, 90.0, 50.0, 0.3, 0.35, t),
            CueKind::Buzz => {
                let d = p;
                let mut rng = Rng::new(0xB022 + index as u64);
                let mut gain = Param::new(1.0).set(t, 0.0);
                for i in 0..28 {
                    gain = gain.set(
                        t + i as f64 * d / 28.0,
                        if rng.next() < 0.5 { 0.05 } else { 0.0 },
                    );
                }
                gain = gain.set(t + d, 0.0);
                self.voices.push(Voice {
                    src: Source::Osc {
                        wave: Sawtooth,
                        freq: Param::new(100.0),
                        phase: 0.0,
                    },
                    filter: Some(Filter::new(Lowpass, Param::new(900.0), 1.0)),
                    gain,
                    start: t,
                    stop: t + d + 0.05,
                });
            }
            CueKind::Chime => {
                for (i, (m, a)) in [(1.0, 0.1), (1.5, 0.07), (2.0, 0.05), (3.0, 0.025)]
                    .into_iter()
                    .enumerate()
                {
                    self.osc(Sine, 660.0 * p * m, 0.0, 1.8, a, t + i as f64 * 0.05);
                }
            }
            // Chord changes are part of the drone voices.
            CueKind::Drone => {}
        }
    }

    /// The mood drone: a triangle and two sines on the chord, through a
    /// 700 Hz low pass. Fades in from the start; glides to each new chord
    /// (time constant 0.6 s); fades out over the last half second.
    fn drone(&mut self, start: Mood, cues: &[Cue], duration: f64) {
        let gain =
            Param::new(0.0)
                .target(0.0, 0.045, 0.4)
                .target((duration - 0.5).max(0.0), 0.0, 0.15);
        let changes: Vec<(f64, [f64; 3])> = cues
            .iter()
            .filter(|c| c.kind == CueKind::Drone)
            .filter_map(|c| c.mood.map(|m| (c.t, chord(m))))
            .collect();
        for (i, f0) in chord(start).into_iter().enumerate() {
            let mut freq = Param::new(f0);
            for &(t, f) in &changes {
                freq = freq.target(t, f[i], 0.6);
            }
            self.voices.push(Voice {
                src: Source::Osc {
                    wave: if i == 0 { Wave::Triangle } else { Wave::Sine },
                    freq,
                    phase: 0.0,
                },
                filter: Some(Filter::new(FilterKind::Lowpass, Param::new(700.0), 1.0)),
                gain: gain.clone(),
                start: 0.0,
                stop: f64::INFINITY,
            });
        }
    }
}

fn render_voice(v: &mut Voice, noise: &[f64], out: &mut [f64]) {
    let first = (v.start * SR).ceil().max(0.0) as usize;
    let last = ((v.stop * SR).ceil().max(0.0) as usize).min(out.len());
    for (n, o) in out.iter_mut().enumerate().take(last).skip(first) {
        let t = n as f64 / SR;
        let x = match &mut v.src {
            Source::Osc { wave, freq, phase } => {
                let f = freq.at(t);
                let dt = (f / SR).min(0.5);
                let ph = *phase;
                // Web Audio defines every wave as a sine series, so each starts
                // at 0 and rises: the triangle peaks a quarter in, the
                // sawtooth wraps half way.
                let s = match wave {
                    Wave::Sine => (TAU * ph).sin(),
                    Wave::Triangle => 4.0 * (((ph + 0.75) % 1.0) - 0.5).abs() - 1.0,
                    Wave::Sawtooth => {
                        let p2 = (ph + 0.5) % 1.0;
                        2.0 * p2 - 1.0 - blep(p2, dt)
                    }
                    Wave::Square => {
                        let sq = if ph < 0.5 { 1.0 } else { -1.0 };
                        sq + blep(ph, dt) - blep((ph + 0.5) % 1.0, dt)
                    }
                };
                *phase = (ph + f / SR).rem_euclid(1.0);
                s
            }
            Source::Noise { pos } => {
                let s = noise[*pos];
                *pos = (*pos + 1) % noise.len();
                s
            }
        };
        let y = match &mut v.filter {
            Some(f) => f.process(x, t),
            None => x,
        };
        *o += y * v.gain.at(t);
    }
}

/// Mixes every cue and the drone into mono samples at 48 kHz, `duration`
/// seconds long. Pass the scene's cue list (it includes the window clicks).
pub fn mix(cues: &[Cue], start_mood: Mood, duration: f64) -> Vec<f32> {
    let len = (duration * SR).ceil() as usize;
    let mut synth = Synth { voices: Vec::new() };
    synth.drone(start_mood, cues, duration);
    for (i, c) in cues.iter().enumerate() {
        synth.cue(c, i);
    }
    let mut rng = Rng::new(0x5EED);
    let noise: Vec<f64> = (0..SAMPLE_RATE).map(|_| rng.next() * 2.0 - 1.0).collect();
    let mut out = vec![0.0f64; len];
    for v in &mut synth.voices {
        render_voice(v, &noise, &mut out);
    }
    // A 20 ms fade at the very end so the file never stops on a click.
    let fade = (0.02 * SR) as usize;
    for (k, o) in out.iter_mut().rev().take(fade).enumerate() {
        *o *= k as f64 / fade as f64;
    }
    out.into_iter()
        .map(|s| (s * MASTER).clamp(-1.0, 1.0) as f32)
        .collect()
}

/// Writes mono samples as a 16-bit stereo WAV.
pub fn write_wav(w: &mut impl Write, samples: &[f32]) -> io::Result<()> {
    let channels: u16 = 2;
    let data_len = (samples.len() * channels as usize * 2) as u32;
    w.write_all(b"RIFF")?;
    w.write_all(&(36 + data_len).to_le_bytes())?;
    w.write_all(b"WAVEfmt ")?;
    w.write_all(&16u32.to_le_bytes())?;
    w.write_all(&1u16.to_le_bytes())?;
    w.write_all(&channels.to_le_bytes())?;
    w.write_all(&SAMPLE_RATE.to_le_bytes())?;
    w.write_all(&(SAMPLE_RATE * channels as u32 * 2).to_le_bytes())?;
    w.write_all(&(channels * 2).to_le_bytes())?;
    w.write_all(&16u16.to_le_bytes())?;
    w.write_all(b"data")?;
    w.write_all(&data_len.to_le_bytes())?;
    let mut buf = Vec::with_capacity(data_len as usize);
    for &s in samples {
        let v = (s as f64 * 32767.0).round() as i16;
        for _ in 0..channels {
            buf.extend_from_slice(&v.to_le_bytes());
        }
    }
    w.write_all(&buf)
}

/// RMS level of each `window`-second slice, for tests and checks.
pub fn envelope(samples: &[f32], window: f64) -> Vec<f64> {
    let n = ((window * SR) as usize).max(1);
    samples
        .chunks(n)
        .map(|c| (c.iter().map(|&s| (s as f64).powi(2)).sum::<f64>() / c.len() as f64).sqrt())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cue(t: f64, kind: CueKind, param: Option<f64>) -> Cue {
        Cue::new(t, kind, param)
    }

    #[test]
    fn exponential_envelope_matches_web_audio() {
        let g = env(1.0, 0.01, 0.5, 0.2);
        assert!((g.at(1.0) - 0.0001).abs() < 1e-12);
        assert!((g.at(1.01) - 0.5).abs() < 1e-12);
        // Halfway through an exponential ramp is the geometric mean.
        assert!((g.at(1.005) - (0.0001f64 * 0.5).sqrt()).abs() < 1e-9);
        assert!((g.at(1.11) - (0.5f64 * 0.0001).sqrt()).abs() < 1e-9);
        assert!((g.at(2.0) - 0.0001).abs() < 1e-12);
    }

    #[test]
    fn set_target_approaches_its_goal() {
        let p = Param::new(0.0).target(0.0, 1.0, 0.5);
        assert!((p.at(0.5) - (1.0 - (-1.0f64).exp())).abs() < 1e-12);
        let q = Param::new(100.0).target(1.0, 200.0, 0.6);
        assert_eq!(q.at(0.9), 100.0);
        assert!((q.at(1.6) - (200.0 - 100.0 * (-1.0f64).exp())).abs() < 1e-9);
    }

    #[test]
    fn sounds_start_on_their_cue_sample() {
        for kind in [
            CueKind::Pop,
            CueKind::Tick,
            CueKind::Click,
            CueKind::Thump,
            CueKind::Chime,
        ] {
            let t = 0.5;
            let mut synth = Synth { voices: Vec::new() };
            synth.cue(&cue(t, kind, Some(1.0)), 0);
            let mut out = vec![0.0; SAMPLE_RATE as usize];
            let noise: Vec<f64> = (0..1000)
                .map(|i| ((i * 7919) % 1000) as f64 / 500.0 - 1.0)
                .collect();
            for v in &mut synth.voices {
                render_voice(v, &noise, &mut out);
            }
            // A sine starts at phase 0, so its first sample is exactly zero.
            let first = out.iter().position(|s| s.abs() > 1e-12).unwrap();
            let at = (t * SR) as usize;
            assert!(
                first == at || first == at + 1,
                "{kind:?} starts at sample {first}, cue at {at}"
            );
        }
    }

    #[test]
    fn mix_is_deterministic_and_sized() {
        let cues = vec![
            cue(0.5, CueKind::Whoosh, None),
            cue(0.6, CueKind::Pop, Some(1.0)),
            cue(1.0, CueKind::Buzz, Some(1.2)),
            cue(2.0, CueKind::Thump, None),
        ];
        let a = mix(&cues, Mood::Night, 3.0);
        assert_eq!(a.len(), 3 * SAMPLE_RATE as usize);
        assert_eq!(a, mix(&cues, Mood::Night, 3.0));
        let peak = a.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        assert!(peak > 0.1 && peak <= 1.0, "peak {peak}");
    }

    #[test]
    fn wav_header_is_valid() {
        let mut buf = Vec::new();
        write_wav(&mut buf, &[0.0, 0.5, -0.5]).unwrap();
        assert_eq!(&buf[0..4], b"RIFF");
        assert_eq!(&buf[8..16], b"WAVEfmt ");
        assert_eq!(
            u32::from_le_bytes(buf[24..28].try_into().unwrap()),
            SAMPLE_RATE
        );
        assert_eq!(u32::from_le_bytes(buf[40..44].try_into().unwrap()), 12);
        assert_eq!(buf.len(), 44 + 12);
        assert_eq!(i16::from_le_bytes(buf[48..50].try_into().unwrap()), 16384);
    }
}
