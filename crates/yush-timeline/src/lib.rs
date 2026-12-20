//! Compiles a parsed script into absolute-time events, text blocks and
//! audio cues, using the timing rules in `docs/SCRIPT_SPEC.md`.
//!
//! The arithmetic follows the reference prototype step for step (same
//! operation order), so times match it to well under a millisecond.

use serde::{Serialize, Serializer};
use std::fmt::Display;
use yush_script::{Camera, Command, Lights, Mood, Script, Sun, World};

pub use yush_script;

/// Timing constants from the spec, shared with the scene and audio stages.
pub mod timing {
    /// Where the cursor starts.
    pub const START: f64 = 0.5;
    /// Held after the last command.
    pub const TAIL: f64 = 1.4;
    pub const MOOD_BLEND: f64 = 1.8;
    pub const MOOD_ADVANCE: f64 = 0.25;
    /// Gap between successive words of a `say`.
    pub const WORD_STAGGER: f64 = 0.13;
    /// How long one word takes to land.
    pub const WORD_ANIM: f64 = 0.45;
    pub const SUN_MOVE: f64 = 2.6;
    pub const SUN_ADVANCE: f64 = 0.4;
    pub const CAMERA_MOVE: f64 = 3.2;
    pub const CAMERA_ADVANCE: f64 = 0.2;
    pub const LIGHTS_ON: f64 = 1.6;
    pub const LIGHTS_OFF: f64 = 0.8;
    pub const LIGHTS_FLICKER: f64 = 1.2;
    /// Exit time of a `say` block before the next block starts.
    pub const SAY_EXIT: f64 = 0.38;
    /// Exit time of a `count` block before the next block starts.
    pub const COUNT_EXIT: f64 = 0.4;
    /// Most tick sounds one count makes.
    pub const MAX_TICKS: usize = 60;
    /// Samples used to find where a count's integer value changes.
    pub const COUNT_SAMPLES: usize = 240;
}
use timing::*;

fn display<S: Serializer, T: Display>(v: &T, s: S) -> Result<S::Ok, S::Error> {
    s.collect_str(v)
}

fn display_opt<S: Serializer, T: Display>(v: &Option<T>, s: S) -> Result<S::Ok, S::Error> {
    match v {
        Some(v) => s.collect_str(v),
        None => s.serialize_none(),
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Timeline {
    #[serde(serialize_with = "display")]
    pub world: World,
    /// The palette at t = 0: the first mood in the script, or night.
    #[serde(serialize_with = "display")]
    pub start_mood: Mood,
    pub duration: f64,
    pub moods: Vec<MoodChange>,
    pub texts: Vec<TextBlock>,
    pub lights: Vec<LightsChange>,
    pub suns: Vec<SunMove>,
    pub cameras: Vec<CameraMove>,
    /// Sorted by time; ties keep script order. Clicks for `lights on/off`
    /// are not here: they follow the scene's windows and are added after
    /// scene layout.
    pub cues: Vec<Cue>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MoodChange {
    #[serde(serialize_with = "display")]
    pub mood: Mood,
    pub t0: f64,
    pub len: f64,
    pub line: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum TextBlock {
    Say {
        text: String,
        words: Vec<String>,
        t0: f64,
        /// When the next text block starts; `None` for the last block, which
        /// stays to the end.
        t_end: Option<f64>,
        line: usize,
    },
    Count {
        from: f64,
        to: f64,
        label: Option<String>,
        t0: f64,
        len: f64,
        t_end: Option<f64>,
        /// When the label starts to appear (0.1 s after the number lands).
        label_t0: Option<f64>,
        line: usize,
    },
}

impl TextBlock {
    pub fn t0(&self) -> f64 {
        match self {
            TextBlock::Say { t0, .. } | TextBlock::Count { t0, .. } => *t0,
        }
    }
    fn set_t_end(&mut self, end: Option<f64>) {
        match self {
            TextBlock::Say { t_end, .. } | TextBlock::Count { t_end, .. } => *t_end = end,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LightsChange {
    #[serde(serialize_with = "display")]
    pub mode: Lights,
    pub t0: f64,
    pub len: f64,
    pub line: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SunMove {
    #[serde(serialize_with = "display")]
    pub motion: Sun,
    pub t0: f64,
    pub len: f64,
    pub line: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CameraMove {
    #[serde(serialize_with = "display")]
    pub motion: Camera,
    pub t0: f64,
    pub len: f64,
    pub line: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum CueKind {
    Swell,
    Drone,
    Whoosh,
    Pop,
    Tick,
    Thump,
    Click,
    Thunk,
    Buzz,
    Chime,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Cue {
    pub t: f64,
    pub kind: CueKind,
    /// Pitch factor (pop, tick, click, chime, swell) or duration in seconds (buzz).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub param: Option<f64>,
    /// The chord for a drone change.
    #[serde(
        skip_serializing_if = "Option::is_none",
        serialize_with = "display_opt"
    )]
    pub mood: Option<Mood>,
}

impl Cue {
    pub fn new(t: f64, kind: CueKind, param: Option<f64>) -> Self {
        Cue {
            t,
            kind,
            param,
            mood: None,
        }
    }
}

fn clamp(x: f64, lo: f64, hi: f64) -> f64 {
    x.max(lo).min(hi)
}

fn lerp(a: f64, b: f64, u: f64) -> f64 {
    a + (b - a) * u
}

/// JavaScript's `Math.round`: halves round up.
fn round_half_up(x: f64) -> f64 {
    (x + 0.5).floor()
}

/// The count's eased progress: 1 − (1 − p)^2.2.
pub fn count_curve(p: f64) -> f64 {
    1.0 - (1.0 - p).powf(2.2)
}

/// How long a count rolls.
pub fn count_len(from: f64, to: f64) -> f64 {
    clamp(1.3 + (to - from).abs() * 0.03, 1.6, 3.2)
}

/// Words of a `say`, split on whitespace.
pub fn say_words(text: &str) -> Vec<String> {
    text.split_whitespace().map(str::to_owned).collect()
}

/// Cursor advance for a `say`: 0.55 + 0.13·n + 1.05 + 0.012·c, where n is
/// the word count and c the character count (Unicode scalar values).
pub fn say_advance(text: &str) -> f64 {
    let n = say_words(text).len() as f64;
    let c = text.chars().count() as f64;
    0.55 + n * WORD_STAGGER + 1.05 + c * 0.012
}

/// Compiles a valid script. Infallible: everything that can go wrong was
/// caught by the parser.
pub fn compile(script: &Script) -> Timeline {
    let mut t = START;
    let mut moods = Vec::new();
    let mut texts = Vec::new();
    let mut lights = Vec::new();
    let mut suns = Vec::new();
    let mut cameras = Vec::new();
    let mut cues = Vec::new();

    for l in &script.commands {
        let line = l.line;
        match &l.command {
            Command::Mood(m) => {
                moods.push(MoodChange {
                    mood: *m,
                    t0: t,
                    len: MOOD_BLEND,
                    line,
                });
                cues.push(Cue::new(t, CueKind::Swell, None));
                cues.push(Cue {
                    mood: Some(*m),
                    ..Cue::new(t, CueKind::Drone, None)
                });
                t += MOOD_ADVANCE;
            }
            Command::Say(text) => {
                let words = say_words(text);
                cues.push(Cue::new(t, CueKind::Whoosh, None));
                for i in 0..words.len() {
                    let fi = i as f64;
                    cues.push(Cue::new(
                        t + fi * WORD_STAGGER + 0.04,
                        CueKind::Pop,
                        Some(1.0 + fi * 0.07),
                    ));
                }
                let advance = say_advance(text);
                texts.push(TextBlock::Say {
                    text: text.clone(),
                    words,
                    t0: t,
                    t_end: None,
                    line,
                });
                t += advance;
            }
            Command::Count { from, to, label } => {
                let (a, b) = (*from, *to);
                let len = count_len(a, b);
                count_ticks(t, a, b, len, &mut cues);
                cues.push(Cue::new(t + len, CueKind::Thump, None));
                if label.is_some() {
                    cues.push(Cue::new(t + len + 0.15, CueKind::Pop, Some(0.8)));
                }
                texts.push(TextBlock::Count {
                    from: a,
                    to: b,
                    label: label.clone(),
                    t0: t,
                    len,
                    t_end: None,
                    label_t0: label.as_ref().map(|_| t + len + 0.1),
                    line,
                });
                t += len + 1.2;
            }
            Command::Lights(mode) => {
                let (len, advance) = match mode {
                    Lights::On => (LIGHTS_ON, 0.6),
                    Lights::Off => (LIGHTS_OFF, 0.4),
                    Lights::Flicker => (LIGHTS_FLICKER, 1.0),
                };
                lights.push(LightsChange {
                    mode: *mode,
                    t0: t,
                    len,
                    line,
                });
                match mode {
                    Lights::Flicker => {
                        cues.push(Cue::new(t, CueKind::Buzz, Some(len)));
                        for i in 0..6 {
                            cues.push(Cue::new(
                                t + i as f64 * len / 6.0 + 0.05,
                                CueKind::Click,
                                Some(1.2),
                            ));
                        }
                    }
                    Lights::Off => cues.push(Cue::new(t, CueKind::Thunk, None)),
                    Lights::On => {}
                }
                t += advance;
            }
            Command::Sun(motion) => {
                suns.push(SunMove {
                    motion: *motion,
                    t0: t,
                    len: SUN_MOVE,
                    line,
                });
                let pitch = if *motion == Sun::Rise { 1.0 } else { 0.75 };
                cues.push(Cue::new(t + 0.5, CueKind::Chime, Some(pitch)));
                t += SUN_ADVANCE;
            }
            Command::Camera(motion) => {
                cameras.push(CameraMove {
                    motion: *motion,
                    t0: t,
                    len: CAMERA_MOVE,
                    line,
                });
                cues.push(Cue::new(t, CueKind::Swell, Some(0.5)));
                t += CAMERA_ADVANCE;
            }
            Command::Wait(s) => t += s,
        }
    }

    let duration = t + TAIL;
    let starts: Vec<f64> = texts.iter().map(TextBlock::t0).collect();
    for (i, block) in texts.iter_mut().enumerate() {
        block.set_t_end(starts.get(i + 1).copied());
    }
    // Stable: cues at the same time keep the order they were made in.
    cues.sort_by(|x, y| x.t.total_cmp(&y.t));

    Timeline {
        world: script.world,
        start_mood: moods.first().map(|m| m.mood).unwrap_or(Mood::Night),
        duration,
        moods,
        texts,
        lights,
        suns,
        cameras,
        cues,
    }
}

/// A tick each time the shown integer changes, thinned evenly to at most
/// `MAX_TICKS`, pitch rising across the roll.
fn count_ticks(t: f64, a: f64, b: f64, len: f64, cues: &mut Vec<Cue>) {
    let steps = (round_half_up(b) - round_half_up(a)).abs();
    let every = (steps / MAX_TICKS as f64).ceil().max(1.0) as usize;
    let mut prev = round_half_up(a);
    let mut n = 0usize;
    let samples = COUNT_SAMPLES as f64;
    for i in 1..=COUNT_SAMPLES {
        let fi = i as f64;
        let v = round_half_up(lerp(a, b, count_curve(fi / samples)));
        if v != prev {
            if n.is_multiple_of(every) {
                cues.push(Cue::new(
                    t + len * fi / samples,
                    CueKind::Tick,
                    Some(1.0 + 0.8 * fi / samples),
                ));
            }
            n += 1;
            prev = v;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tl(src: &str) -> Timeline {
        compile(&yush_script::parse(src).unwrap())
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn cursor_rules() {
        // mood +0.25, sun +0.4, camera +0.2, lights on +0.6, off +0.4, flicker +1, wait +s
        let t =
            tl("mood night\nsun rise\ncamera push\nlights on\nlights off\nlights flicker\nwait 2");
        assert!(close(
            t.duration,
            0.5 + 0.25 + 0.4 + 0.2 + 0.6 + 0.4 + 1.0 + 2.0 + 1.4
        ));
        assert!(close(t.suns[0].t0, 0.75));
        assert!(close(t.cameras[0].t0, 1.15));
        assert_eq!(t.start_mood, Mood::Night);
    }

    #[test]
    fn say_timing_and_pops() {
        let t = tl("say \"Once a year,\"");
        // n = 3 words, c = 12 chars
        assert!(close(
            t.duration,
            0.5 + 0.55 + 3.0 * 0.13 + 1.05 + 12.0 * 0.012 + 1.4
        ));
        let pops: Vec<_> = t.cues.iter().filter(|c| c.kind == CueKind::Pop).collect();
        assert_eq!(pops.len(), 3);
        assert!(close(pops[2].t, 0.5 + 0.26 + 0.04));
        assert!(close(pops[2].param.unwrap(), 1.14));
    }

    #[test]
    fn text_blocks_end_when_the_next_starts() {
        let t = tl("say \"a b\"\ncount 0 48 \"hours\"\nsay \"c\"");
        let starts: Vec<f64> = t.texts.iter().map(TextBlock::t0).collect();
        match &t.texts[0] {
            TextBlock::Say { t_end, .. } => assert_eq!(*t_end, Some(starts[1])),
            _ => panic!(),
        }
        match &t.texts[1] {
            TextBlock::Count {
                t_end,
                label_t0,
                len,
                t0,
                ..
            } => {
                assert_eq!(*t_end, Some(starts[2]));
                assert!(close(label_t0.unwrap(), t0 + len + 0.1));
            }
            _ => panic!(),
        }
        match &t.texts[2] {
            TextBlock::Say { t_end, .. } => assert_eq!(*t_end, None),
            _ => panic!(),
        }
    }

    #[test]
    fn count_length_and_ticks() {
        assert!(close(count_len(0.0, 1.0), 1.6));
        assert!(close(count_len(0.0, 48.0), 1.3 + 48.0 * 0.03));
        assert!(close(count_len(2860.0, 5364.0), 3.2));
        let ticks = |src| {
            tl(src)
                .cues
                .iter()
                .filter(|c| c.kind == CueKind::Tick)
                .count()
        };
        assert_eq!(ticks("count 0 48 \"h\""), 48);
        assert!(ticks("count 0 1000") <= MAX_TICKS);
        let t = tl("count 5");
        assert!(
            !t.cues.iter().any(|c| c.kind == CueKind::Pop),
            "no label, no label pop"
        );
    }

    #[test]
    fn lights_cues() {
        let t = tl("lights flicker");
        assert_eq!(
            t.cues.iter().filter(|c| c.kind == CueKind::Click).count(),
            6
        );
        assert_eq!(t.cues[0].kind, CueKind::Buzz);
        let t = tl("lights off");
        assert_eq!(t.cues.len(), 1);
        assert_eq!(t.cues[0].kind, CueKind::Thunk);
        assert!(
            tl("lights on").cues.is_empty(),
            "window clicks come from the scene"
        );
    }

    #[test]
    fn world_and_defaults() {
        let t = tl("world studio\nsay \"x\"");
        assert_eq!(t.world, World::Studio);
        assert_eq!(t.start_mood, Mood::Night);
    }

    #[test]
    fn cues_sorted_and_stable() {
        let t = tl("mood dusk\nsay \"a b c\"\nsun set");
        assert!(t.cues.windows(2).all(|w| w[0].t <= w[1].t));
        assert_eq!(t.cues[0].kind, CueKind::Swell);
        assert_eq!(t.cues[1].kind, CueKind::Drone);
        assert_eq!(t.cues[1].mood, Some(Mood::Dusk));
    }
}
