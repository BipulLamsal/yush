//! The `yush` command line: `check`, `timeline`, `frame`, `render`.

use std::process::ExitCode;

const USAGE: &str = "usage:
  yush check <story.yush>       validate a script; prints every error
  yush timeline <story.yush>    print the compiled timeline as JSON
  yush frame <story.yush> --t <seconds> -o <frame.png> [--width <px>] [--no-grain]
                                render one frame (default 1080 wide, 9:16)
  yush render <story.yush> -o <video.mp4> [--fps 30|60] [--width <px>]
                                render the scored video (needs ffmpeg)";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(msg) => {
            eprintln!("{msg}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: &[String]) -> Result<(), String> {
    let (cmd, rest) = match args.split_first() {
        None => {
            println!("{USAGE}");
            return Ok(());
        }
        Some((c, rest)) => (c.as_str(), rest),
    };
    match cmd {
        "-h" | "--help" | "help" => {
            println!("{USAGE}");
            Ok(())
        }
        "check" => {
            let (path, script) = load(cmd, rest)?;
            let tl = yush_timeline::compile(&script);
            println!(
                "{path}: ok. {} commands, world {}, {:.1} s.",
                script.commands.len(),
                tl.world,
                tl.duration
            );
            Ok(())
        }
        "timeline" => {
            let (_, script) = load(cmd, rest)?;
            let tl = yush_timeline::compile(&script);
            println!(
                "{}",
                serde_json::to_string_pretty(&tl).expect("timeline serializes")
            );
            Ok(())
        }
        "frame" => frame(rest),
        "render" => render(rest),
        other => Err(format!(
            "unknown command \"{other}\". Commands: check, timeline, frame, render.\n\n{USAGE}"
        )),
    }
}

/// Reads and parses the one script argument. Parse errors come back as one
/// message per line, prefixed with the file name.
fn load(cmd: &str, rest: &[String]) -> Result<(String, yush_script::Script), String> {
    let [path] = rest else {
        return Err(format!(
            "yush {cmd} needs one script file, like: yush {cmd} story.yush"
        ));
    };
    let src =
        std::fs::read_to_string(path).map_err(|e| format!("{path}: can't read the file: {e}."))?;
    match yush_script::parse(&src) {
        Ok(s) => Ok((path.clone(), s)),
        Err(errors) => {
            let n = errors.len();
            let lines: Vec<String> = errors.iter().map(|e| format!("{path}: {e}")).collect();
            Err(format!(
                "{}\n{n} error{} found.",
                lines.join("\n"),
                if n == 1 { "" } else { "s" }
            ))
        }
    }
}

struct FrameArgs {
    script: String,
    t: f64,
    out: String,
    width: u32,
    grain: bool,
}

fn frame_args(rest: &[String]) -> Result<FrameArgs, String> {
    const HOW: &str = "like: yush frame story.yush --t 8.6 -o frame.png";
    let (mut script, mut t, mut out, mut width, mut grain) = (None, None, None, 1080u32, true);
    let mut it = rest.iter();
    while let Some(a) = it.next() {
        let mut value = |name: &str| {
            it.next()
                .ok_or_else(|| format!("{name} needs a value, {HOW}."))
        };
        match a.as_str() {
            "--t" => {
                let v = value("--t")?;
                let n: f64 = v
                    .parse()
                    .map_err(|_| format!("--t takes seconds as a number, not \"{v}\", {HOW}."))?;
                if !n.is_finite() || n < 0.0 {
                    return Err(format!("--t takes seconds from 0 up, not {v}."));
                }
                t = Some(n);
            }
            "-o" | "--out" => out = Some(value("-o")?.clone()),
            "--width" => {
                let v = value("--width")?;
                width = v
                    .parse()
                    .ok()
                    .filter(|w| (16..=4320).contains(w) && w % 2 == 0)
                    .ok_or_else(|| {
                        format!(
                            "--width takes an even number of pixels from 16 to 4320, not \"{v}\"."
                        )
                    })?;
            }
            "--no-grain" => grain = false,
            s if s.starts_with('-') => {
                return Err(format!(
                    "unknown option \"{s}\". Options: --t, -o, --width, --no-grain."
                ));
            }
            s if script.is_none() => script = Some(s.to_string()),
            s => {
                return Err(format!(
                    "yush frame takes one script, but got a second: \"{s}\"."
                ));
            }
        }
    }
    Ok(FrameArgs {
        script: script.ok_or_else(|| format!("yush frame needs a script file, {HOW}."))?,
        t: t.ok_or_else(|| format!("yush frame needs a time, {HOW}."))?,
        out: out.ok_or_else(|| format!("yush frame needs an output file, {HOW}."))?,
        width,
        grain,
    })
}

fn frame(rest: &[String]) -> Result<(), String> {
    let a = frame_args(rest)?;
    let (_, script) = load("frame", std::slice::from_ref(&a.script))?;
    let scene = yush_scene::Scene::new(yush_timeline::compile(&script));
    let list = scene.frame(
        a.t,
        yush_scene::FrameOptions {
            text: true,
            grain: a.grain,
        },
    );
    let height = a.width * 16 / 9;
    let mut renderer = yush_render::Renderer::new().map_err(|e| e.to_string())?;
    let pixels = renderer.render(&list, a.width, height);
    write_png(&a.out, a.width, height, &pixels)?;
    println!("{}: frame at {:.3} s, {}x{height}.", a.out, a.t, a.width);
    Ok(())
}

fn write_png(path: &str, width: u32, height: u32, rgba: &[u8]) -> Result<(), String> {
    let file =
        std::fs::File::create(path).map_err(|e| format!("{path}: can't create the file: {e}."))?;
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), width, height);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut w = enc.write_header().map_err(|e| format!("{path}: {e}."))?;
    w.write_image_data(rgba)
        .map_err(|e| format!("{path}: {e}."))?;
    Ok(())
}

fn render(rest: &[String]) -> Result<(), String> {
    const HOW: &str = "like: yush render story.yush -o story.mp4";
    let (mut script, mut out) = (None, None);
    let mut opts = yush_export::Options::default();
    let mut it = rest.iter();
    while let Some(a) = it.next() {
        let mut value = |name: &str| {
            it.next()
                .ok_or_else(|| format!("{name} needs a value, {HOW}."))
        };
        match a.as_str() {
            "-o" | "--out" => out = Some(value("-o")?.clone()),
            "--fps" => {
                let v = value("--fps")?;
                opts.fps = match v.as_str() {
                    "30" => 30,
                    "60" => 60,
                    _ => return Err(format!("--fps takes 30 or 60, not \"{v}\".")),
                };
            }
            "--width" => {
                let v = value("--width")?;
                opts.width = v
                    .parse()
                    .ok()
                    .filter(|w| (16..=4320).contains(w) && w % 2 == 0)
                    .ok_or_else(|| {
                        format!(
                            "--width takes an even number of pixels from 16 to 4320, not \"{v}\"."
                        )
                    })?;
            }
            s if s.starts_with('-') => {
                return Err(format!(
                    "unknown option \"{s}\". Options: -o, --fps, --width."
                ));
            }
            s if script.is_none() => script = Some(s.to_string()),
            s => {
                return Err(format!(
                    "yush render takes one script, but got a second: \"{s}\"."
                ));
            }
        }
    }
    let script = script.ok_or_else(|| format!("yush render needs a script file, {HOW}."))?;
    let out = out.ok_or_else(|| format!("yush render needs an output file, {HOW}."))?;
    let (_, parsed) = load("render", std::slice::from_ref(&script))?;
    let scene = yush_scene::Scene::new(yush_timeline::compile(&parsed));
    let mut renderer = yush_render::Renderer::new().map_err(|e| e.to_string())?;
    let mut shown = 0;
    let report = yush_export::export_mp4(
        &scene,
        &mut renderer,
        std::path::Path::new(&out),
        opts,
        |done, total| {
            let pct = done * 10 / total;
            if pct > shown {
                shown = pct;
                eprint!("\r{out}: {}%", pct * 10);
            }
        },
    )
    .map_err(|e| format!("{out}: {e}"))?;
    eprintln!();
    println!(
        "{out}: {:.1} s video, {} frames at {} fps, {}x{}. Rendered in {:.1} s ({:.1}x real time).",
        report.duration,
        report.frames,
        opts.fps,
        opts.width,
        opts.height(),
        report.seconds,
        report.speed()
    );
    Ok(())
}
