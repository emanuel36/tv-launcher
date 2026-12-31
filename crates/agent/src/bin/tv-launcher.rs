//! The launcher without a console, which is what the user installs. `tv-agent` is the same program
//! with commands.

#![windows_subsystem = "windows"]

use tv_agent::system;
use tv_core::texts::{Text, text};

fn main() -> std::process::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if tv_agent::start::run(&args).is_ok() {
        return std::process::ExitCode::SUCCESS;
    }
    let has = |name: &str| args.iter().any(|arg| arg == name);
    let what = match (has("--install"), has("--uninstall")) {
        (true, _) => Some(Text::NotInstalled),
        (_, true) => Some(Text::NotRemoved),
        // The launcher writes its errors in its own log.
        _ => None,
    };
    if let Some(what) = what.filter(|_| !has("--background")) {
        system::show_error(&text(system::language(), &what));
    }
    std::process::ExitCode::FAILURE
}
