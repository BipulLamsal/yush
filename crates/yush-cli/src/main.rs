//! The `yush` command line. Commands arrive phase by phase (see `docs/PHASES.md`):
//! `check` and `timeline` in Phase 1, `frame` in Phase 2, `render` in Phase 4.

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
