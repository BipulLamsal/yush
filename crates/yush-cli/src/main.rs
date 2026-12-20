//! The `yush` command line: `check`, `timeline`, `frame`, `render`.

use std::process::ExitCode;

const USAGE: &str = "usage:
  yush check <story.yush>       validate a script; prints every error
  yush timeline <story.yush>    print the compiled timeline as JSON";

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
        "frame" | "render" => Err(format!(
            "yush {cmd} isn't built yet. Available now: check, timeline."
        )),
        other => Err(format!(
            "unknown command \"{other}\". Commands: check, timeline.\n\n{USAGE}"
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
