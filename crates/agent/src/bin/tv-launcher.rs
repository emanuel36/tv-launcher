//! The launcher without a console, which is what the user installs. `tv-agent` is the same program
//! with commands.

#![windows_subsystem = "windows"]

fn main() -> std::process::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // The launcher writes its errors in its own log.
    match tv_agent::start::run(&args) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(_) => std::process::ExitCode::FAILURE,
    }
}
