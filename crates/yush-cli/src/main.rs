//! The `yush` command line: `check`, `timeline`, `frame`, `render`.

use std::process::ExitCode;

fn main() -> ExitCode {
    let cmd = std::env::args().nth(1);
    match cmd.as_deref() {
        None | Some("-h" | "--help" | "help") => {
            println!("usage: yush <check|timeline|frame|render> <story.yush> [options]");
            ExitCode::SUCCESS
        }
        Some(other) => {
            eprintln!(
                "command \"{other}\" isn't implemented yet. Commands planned: check, timeline, frame, render."
            );
            ExitCode::FAILURE
        }
    }
}
