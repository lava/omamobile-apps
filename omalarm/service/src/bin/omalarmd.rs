// SPDX-License-Identifier: MIT
use std::process::ExitCode;

fn main() -> ExitCode {
    match std::env::args().nth(1).as_deref() {
        None => {}
        Some("--version") => {
            println!("omalarmd {}", omalarm::VERSION);
            return ExitCode::SUCCESS;
        }
        Some(_) => {
            eprintln!("Usage: omalarmd [--version]\nThe alarm service; systemd runs it. Use omalarm to talk to it.");
            return ExitCode::from(2);
        }
    }
    match omalarm::daemon::run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("omalarmd: {e}");
            ExitCode::FAILURE
        }
    }
}
