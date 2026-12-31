//! The options of the launcher, for the program without a console and for the one with commands.

use std::error::Error;
use std::path::PathBuf;
use std::process::Command;

use tv_core::displays::Mode;

use crate::install::{self, Places};
use crate::launcher::{self, Options};
use crate::signals::{self, Signal};
use crate::startup::NAME;
use crate::{folder_games, system};

pub const USAGE: &str = "\
[--data <folder>] [--steam <folder>] [--games <folder>] [--programs <folder>] [--only <id>] \
[--offline] [--log <file>] [--pad <file>] [--background] [--display <file>] \
[--mode <width>x<height>@<hz>] [--power <file>] [--name <name>]";

/// Runs the launcher, or does one of the few things that it can do besides that.
pub fn run(args: &[String]) -> Result<(), Box<dyn Error>> {
    let has = |name: &str| args.iter().any(|arg| arg == name);
    let value = |name: &str| {
        let at = args.iter().position(|arg| arg == name)?;
        args.get(at + 1).map(String::as_str)
    };
    let folder = |name: &str| value(name).map(PathBuf::from);
    let name = value("--name").unwrap_or(NAME);
    if has("--quit") {
        return match signals::send(Signal::Quit) {
            true => Ok(()),
            false => Err("the launcher is not running".into()),
        };
    }
    if has("--install") {
        let places = Places::of_user(name)?;
        let own = std::env::current_exe()?;
        let from = own.parent().ok_or("no folder")?;
        // The installed one has nothing to install, and only opens.
        let is_new = !places.has(&own);
        if is_new {
            install::check(from)?;
            install::stop()?;
        }
        let outcome = is_new.then(|| install::install(from, &places));
        // Even after an error, the one that was there goes on.
        if places.program().is_file() {
            let others = args.iter().filter(|arg| *arg != "--install");
            Command::new(places.program()).args(others).spawn()?;
        }
        return outcome.unwrap_or(Ok(()));
    }
    if has("--uninstall") {
        let places = Places::of_user(name)?;
        install::stop()?;
        if install::leave_to_copy(&places, args)? {
            return Ok(());
        }
        return install::uninstall(&places);
    }
    let data = folder("--data").map_or_else(launcher::data_folder, Ok)?;
    let mode = value("--mode").map(|it| Mode::parse(it).ok_or("the mode is not right"));
    launcher::run(Options {
        steam: folder("--steam").or_else(system::steam_folder),
        games: folder("--games").map_or_else(folder_games::roots, |games| vec![games]),
        programs: folder("--programs"),
        only: value("--only").map(str::to_owned),
        pad: folder("--pad"),
        background: has("--background"),
        display: folder("--display"),
        mode: mode.transpose()?,
        power: folder("--power"),
        name: name.to_owned(),
        offline: has("--offline"),
        log: folder("--log").unwrap_or_else(|| data.join("agent.log")),
        data,
    })
}
