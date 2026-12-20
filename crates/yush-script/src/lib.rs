//! Yush script v0: tokenizer, parser, validator and error messages.
//!
//! Source of truth: `docs/SCRIPT_SPEC.md`. Every error names the line, what is
//! wrong, and what is allowed, because agents fix scripts from these messages.

use std::fmt;

/// A parsed, valid script.
#[derive(Debug, Clone, PartialEq)]
pub struct Script {
    /// The world from the `world` line, or the default.
    pub world: World,
    /// Every command except `world`, in script order.
    pub commands: Vec<Line>,
}

/// One command and the 1-based line it came from.
#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub line: usize,
    pub command: Command,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    Mood(Mood),
    Say(String),
    Count {
        from: f64,
        to: f64,
        label: Option<String>,
    },
    Lights(Lights),
    Sun(Sun),
    Camera(Camera),
    Wait(f64),
}

/// A word the language accepts for one argument slot.
trait Keyword: Sized + Copy + 'static {
    const ALL: &'static [(&'static str, Self)];
    fn name(self) -> &'static str {
        Self::ALL.iter().find(|(_, v)| v.same(self)).unwrap().0
    }
    fn same(self, other: Self) -> bool;
    fn parse(word: &str) -> Option<Self> {
        let w = word.to_lowercase();
        Self::ALL.iter().find(|(n, _)| *n == w).map(|(_, v)| *v)
    }
    fn list() -> String {
        Self::ALL
            .iter()
            .map(|(n, _)| *n)
            .collect::<Vec<_>>()
            .join(", ")
    }
}

macro_rules! keywords {
    ($name:ident { $($variant:ident = $word:literal),+ $(,)? }) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum $name { $($variant),+ }
        impl Keyword for $name {
            const ALL: &'static [(&'static str, Self)] = &[$(($word, $name::$variant)),+];
            fn same(self, other: Self) -> bool { self == other }
        }
        impl $name {
            /// The script word for this value.
            pub fn as_str(self) -> &'static str { Keyword::name(self) }
            /// Every value, in the order the spec lists them.
            pub fn all() -> impl Iterator<Item = Self> { Self::ALL.iter().map(|(_, v)| *v) }
        }
        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { f.write_str(self.as_str()) }
        }
    };
}

keywords!(World { Valley = "valley", City = "city", Lake = "lake", Studio = "studio" });
keywords!(Mood { Night = "night", Dawn = "dawn", Dusk = "dusk", Day = "day", Sunset = "sunset" });
keywords!(Lights { On = "on", Off = "off", Flicker = "flicker" });
keywords!(Sun { Rise = "rise", Set = "set" });
keywords!(Camera { Push = "push", Pull = "pull" });

const COMMANDS: &str = "world, mood, say, count, lights, sun, camera, wait";
pub const MAX_WAIT: f64 = 8.0;

/// A problem on one line of a script.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    /// 1-based line number.
    pub line: usize,
    /// What's wrong and what's allowed, without the `line N:` prefix.
    pub message: String,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {}: {}", self.line, self.message)
    }
}

impl std::error::Error for Error {}

/// One token: a bare word or the text between double quotes.
#[derive(Debug, Clone, PartialEq)]
struct Token {
    text: String,
    quoted: bool,
}

/// Splits a line into tokens. `Err` means a quote was opened and never closed.
fn tokenize(line: &str) -> Result<Vec<Token>, ()> {
    let mut out = Vec::new();
    let mut chars = line.chars().peekable();
    while let Some(&c) = chars.peek() {
        if c.is_whitespace() {
            chars.next();
        } else if c == '"' {
            chars.next();
            let mut text = String::new();
            loop {
                match chars.next() {
                    Some('"') => break,
                    Some(ch) => text.push(ch),
                    None => return Err(()),
                }
            }
            out.push(Token { text, quoted: true });
        } else {
            let mut text = String::new();
            while let Some(&ch) = chars.peek() {
                if ch.is_whitespace() || ch == '"' {
                    break;
                }
                text.push(ch);
                chars.next();
            }
            out.push(Token {
                text,
                quoted: false,
            });
        }
    }
    Ok(out)
}

/// Plain digits with an optional decimal point; commas are ignored (`1,000`).
pub fn parse_number(s: &str) -> Option<f64> {
    if s.starts_with(',') || s.ends_with(',') || s.ends_with('.') {
        return None;
    }
    let digits: String = s.chars().filter(|&c| c != ',').collect();
    let mut dot = false;
    for c in digits.chars() {
        match c {
            '0'..='9' => {}
            '.' if !dot => dot = true,
            _ => return None,
        }
    }
    if digits.is_empty() || digits == "." {
        return None;
    }
    digits.parse().ok()
}

fn fmt_number(n: f64) -> String {
    if n.fract() == 0.0 && n.abs() < 1e15 {
        format!("{}", n as i64)
    } else {
        format!("{n}")
    }
}

/// Parses and validates a whole script, collecting every error.
pub fn parse(source: &str) -> Result<Script, Vec<Error>> {
    let mut errors = Vec::new();
    let mut commands = Vec::new();
    let mut world: Option<(World, usize)> = None;
    let mut first_command = true;

    for (index, raw) in source.lines().enumerate() {
        let line = index + 1;
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed.starts_with("//") {
            continue;
        }
        let is_first = std::mem::replace(&mut first_command, false);
        let err = |message: String| Error { line, message };
        let Ok(tokens) = tokenize(trimmed) else {
            errors.push(err(
                "a quote isn't closed. Put text between two double quotes, like: say \"Once a year,\"."
                    .into(),
            ));
            continue;
        };
        let (head, args) = tokens.split_first().expect("non-empty line has a token");
        if head.quoted {
            errors.push(err(format!(
                "a line starts with a command, not quoted text. Commands: {COMMANDS}."
            )));
            continue;
        }
        let verb = head.text.to_lowercase();
        let result = match verb.as_str() {
            "world" => match keyword::<World>("world", "Worlds", args) {
                Err(m) => Err(m),
                Ok(w) => {
                    if let Some((_, at)) = world {
                        Err(format!(
                            "world is already set on line {at}. A script has one world line."
                        ))
                    } else if !is_first {
                        Err("world goes on the first line. Move it to the top.".into())
                    } else {
                        world = Some((w, line));
                        continue;
                    }
                }
            },
            "mood" => keyword("mood", "Moods", args).map(Command::Mood),
            "lights" => keyword("lights", "Lights", args).map(Command::Lights),
            "sun" => keyword("sun", "Sun", args).map(Command::Sun),
            "camera" => keyword("camera", "Camera", args).map(Command::Camera),
            "say" => say(args),
            "count" => count(args),
            "wait" => wait(args),
            _ => Err(format!(
                "unknown command \"{}\". Commands: {COMMANDS}.",
                head.text
            )),
        };
        match result {
            Ok(command) => commands.push(Line { line, command }),
            Err(message) => errors.push(err(message)),
        }
    }

    if errors.is_empty() && commands.is_empty() {
        errors.push(Error {
            line: 1,
            message: "the script has no commands. Start with a mood, like: mood night.".into(),
        });
    }
    if errors.is_empty() {
        Ok(Script {
            world: world.map(|(w, _)| w).unwrap_or(World::Valley),
            commands,
        })
    } else {
        Err(errors)
    }
}

/// `mood night`, `lights on`, …: exactly one word from a fixed list.
fn keyword<K: Keyword>(cmd: &str, plural: &str, args: &[Token]) -> Result<K, String> {
    let allowed = K::list();
    match args {
        [] => Err(format!("{cmd} needs one word. {plural}: {allowed}.")),
        [one] => K::parse(&one.text).ok_or_else(|| {
            format!(
                "{cmd} \"{}\" isn't available. {plural}: {allowed}.",
                one.text
            )
        }),
        many => Err(format!(
            "{cmd} takes one word, but got {}. {plural}: {allowed}.",
            many.len()
        )),
    }
}

fn say(args: &[Token]) -> Result<Command, String> {
    const LIKE: &str = "like: say \"Once a year,\".";
    match args {
        [] => Err(format!("say needs text in double quotes, {LIKE}")),
        [t] if t.quoted && t.text.trim().is_empty() => {
            Err(format!("say needs some words between the quotes, {LIKE}"))
        }
        [t] if t.quoted => Ok(Command::Say(t.text.clone())),
        _ if args.iter().all(|t| !t.quoted) => {
            Err(format!("say needs its text in double quotes, {LIKE}"))
        }
        _ => Err(format!(
            "say takes one piece of text in double quotes, {LIKE}"
        )),
    }
}

fn count(args: &[Token]) -> Result<Command, String> {
    const LIKE: &str = "like: count 0 48 \"hours\".";
    let mut numbers = Vec::new();
    let mut labels = Vec::new();
    for t in args {
        if t.quoted {
            labels.push(t.text.clone());
        } else if let Some(n) = parse_number(&t.text) {
            if !labels.is_empty() {
                return Err(format!("count puts its numbers before the label, {LIKE}"));
            }
            numbers.push(n);
        } else {
            return Err(format!(
                "\"{}\" isn't a number. count takes plain digits and a label in double quotes, {LIKE}",
                t.text
            ));
        }
    }
    if labels.len() > 1 {
        return Err(format!("count takes one label in double quotes, {LIKE}"));
    }
    let (from, to) = match numbers[..] {
        [] => return Err(format!("count needs a number, {LIKE}")),
        [to] => (0.0, to),
        [from, to] => (from, to),
        _ => {
            return Err(format!(
                "count takes one or two numbers, but got {}, {LIKE}",
                numbers.len()
            ));
        }
    };
    let label = labels.pop().filter(|l| !l.trim().is_empty());
    Ok(Command::Count { from, to, label })
}

fn wait(args: &[Token]) -> Result<Command, String> {
    const ALLOWED: &str = "Wait takes seconds from 0 to 8, like: wait 1.";
    match args {
        [] => Err(format!("wait needs a number of seconds. {ALLOWED}")),
        [t] if !t.quoted => match parse_number(&t.text) {
            Some(s) if s <= MAX_WAIT => Ok(Command::Wait(s)),
            Some(s) => Err(format!("wait {} is too long. {ALLOWED}", fmt_number(s))),
            None => Err(format!("\"{}\" isn't a number. {ALLOWED}", t.text)),
        },
        [t] => Err(format!("\"{}\" isn't a number. {ALLOWED}", t.text)),
        many => Err(format!(
            "wait takes one number, but got {} words. {ALLOWED}",
            many.len()
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok(src: &str) -> Script {
        parse(src).unwrap_or_else(|e| panic!("{src:?} failed: {e:?}"))
    }

    fn one(src: &str) -> Command {
        let s = ok(src);
        assert_eq!(s.commands.len(), 1);
        s.commands[0].command.clone()
    }

    /// The single error message for a script, with its `line N:` prefix.
    fn error(src: &str) -> String {
        let e = parse(src).expect_err(src);
        assert_eq!(e.len(), 1, "{e:?}");
        e[0].to_string()
    }

    #[test]
    fn every_command() {
        assert_eq!(one("mood dusk"), Command::Mood(Mood::Dusk));
        assert_eq!(
            one("say \"Once a year,\""),
            Command::Say("Once a year,".into())
        );
        assert_eq!(
            one("count 0 48 \"hours\""),
            Command::Count {
                from: 0.0,
                to: 48.0,
                label: Some("hours".into())
            }
        );
        assert_eq!(
            one("count 40 \"artists\""),
            Command::Count {
                from: 0.0,
                to: 40.0,
                label: Some("artists".into())
            }
        );
        assert_eq!(
            one("count 2,860 5,364 \"metres\""),
            Command::Count {
                from: 2860.0,
                to: 5364.0,
                label: Some("metres".into())
            }
        );
        assert_eq!(
            one("count 12"),
            Command::Count {
                from: 0.0,
                to: 12.0,
                label: None
            }
        );
        assert_eq!(one("lights flicker"), Command::Lights(Lights::Flicker));
        assert_eq!(one("sun set"), Command::Sun(Sun::Set));
        assert_eq!(one("camera pull"), Command::Camera(Camera::Pull));
        assert_eq!(one("wait 0.6"), Command::Wait(0.6));
        assert_eq!(one("wait 8"), Command::Wait(8.0));
    }

    #[test]
    fn every_keyword_value_parses() {
        for w in World::all() {
            assert_eq!(ok(&format!("world {w}\nmood day")).world, w);
        }
        for m in Mood::all() {
            assert_eq!(one(&format!("mood {m}")), Command::Mood(m));
        }
        for l in Lights::all() {
            assert_eq!(one(&format!("lights {l}")), Command::Lights(l));
        }
    }

    #[test]
    fn case_comments_blank_lines_and_line_numbers() {
        let s = ok("// teaser\n\nWORLD Lake\n  MOOD Night  \nSay \"Keep Case\"\n");
        assert_eq!(s.world, World::Lake);
        assert_eq!(
            s.commands[0],
            Line {
                line: 4,
                command: Command::Mood(Mood::Night)
            }
        );
        assert_eq!(
            s.commands[1],
            Line {
                line: 5,
                command: Command::Say("Keep Case".into())
            }
        );
    }

    #[test]
    fn world_defaults_to_valley() {
        assert_eq!(ok("mood day").world, World::Valley);
    }

    #[test]
    fn numbers() {
        assert_eq!(parse_number("1,000"), Some(1000.0));
        assert_eq!(parse_number("0.6"), Some(0.6));
        assert_eq!(parse_number(".5"), Some(0.5));
        for bad in ["", ".", "1.", "1.2.3", "-3", "4e2", "48h", ",5", "5,"] {
            assert_eq!(parse_number(bad), None, "{bad}");
        }
    }

    #[test]
    fn spec_examples() {
        assert_eq!(
            error("mood day\nsay \"a\"\nmoood dusk"),
            "line 3: unknown command \"moood\". Commands: world, mood, say, count, lights, sun, camera, wait."
        );
        assert_eq!(
            error("mood noon"),
            "line 1: mood \"noon\" isn't available. Moods: night, dawn, dusk, day, sunset."
        );
        assert_eq!(
            error("count \"hours\""),
            "line 1: count needs a number, like: count 0 48 \"hours\"."
        );
        assert_eq!(
            error("world beach"),
            "line 1: world \"beach\" isn't available. Worlds: valley, city, lake, studio."
        );
        assert_eq!(
            error("mood day\nsay \"a\"\nsun rise\nworld city"),
            "line 4: world goes on the first line. Move it to the top."
        );
    }

    #[test]
    fn error_messages() {
        let cases = [
            (
                "mood",
                "line 1: mood needs one word. Moods: night, dawn, dusk, day, sunset.",
            ),
            (
                "mood night day",
                "line 1: mood takes one word, but got 2. Moods: night, dawn, dusk, day, sunset.",
            ),
            (
                "lights dim",
                "line 1: lights \"dim\" isn't available. Lights: on, off, flicker.",
            ),
            (
                "sun up",
                "line 1: sun \"up\" isn't available. Sun: rise, set.",
            ),
            (
                "camera zoom",
                "line 1: camera \"zoom\" isn't available. Camera: push, pull.",
            ),
            (
                "say",
                "line 1: say needs text in double quotes, like: say \"Once a year,\".",
            ),
            (
                "say hello there",
                "line 1: say needs its text in double quotes, like: say \"Once a year,\".",
            ),
            (
                "say \"a\" \"b\"",
                "line 1: say takes one piece of text in double quotes, like: say \"Once a year,\".",
            ),
            (
                "say \"  \"",
                "line 1: say needs some words between the quotes, like: say \"Once a year,\".",
            ),
            (
                "say \"Once a year,",
                "line 1: a quote isn't closed. Put text between two double quotes, like: say \"Once a year,\".",
            ),
            (
                "count 0 48 hours",
                "line 1: \"hours\" isn't a number. count takes plain digits and a label in double quotes, like: count 0 48 \"hours\".",
            ),
            (
                "count 1 2 3",
                "line 1: count takes one or two numbers, but got 3, like: count 0 48 \"hours\".",
            ),
            (
                "count 48 \"a\" \"b\"",
                "line 1: count takes one label in double quotes, like: count 0 48 \"hours\".",
            ),
            (
                "count \"hours\" 48",
                "line 1: count puts its numbers before the label, like: count 0 48 \"hours\".",
            ),
            (
                "wait",
                "line 1: wait needs a number of seconds. Wait takes seconds from 0 to 8, like: wait 1.",
            ),
            (
                "wait 12",
                "line 1: wait 12 is too long. Wait takes seconds from 0 to 8, like: wait 1.",
            ),
            (
                "wait soon",
                "line 1: \"soon\" isn't a number. Wait takes seconds from 0 to 8, like: wait 1.",
            ),
            (
                "wait 1 2",
                "line 1: wait takes one number, but got 2 words. Wait takes seconds from 0 to 8, like: wait 1.",
            ),
            (
                "\"hello\"",
                "line 1: a line starts with a command, not quoted text. Commands: world, mood, say, count, lights, sun, camera, wait.",
            ),
            (
                "// only a comment",
                "line 1: the script has no commands. Start with a mood, like: mood night.",
            ),
            (
                "world city\nworld lake",
                "line 2: world is already set on line 1. A script has one world line.",
            ),
        ];
        for (src, want) in cases {
            assert_eq!(error(src), want, "script: {src:?}");
        }
    }

    #[test]
    fn collects_every_error() {
        let e = parse("mood noon\nsay \"ok\"\nsun up\nwait 99").unwrap_err();
        assert_eq!(e.iter().map(|e| e.line).collect::<Vec<_>>(), [1, 3, 4]);
    }
}
