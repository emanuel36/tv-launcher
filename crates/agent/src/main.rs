use std::error::Error;
use std::path::{Path, PathBuf};

use tv_agent::art::Library;
use tv_agent::launcher::{self, Options};
use tv_agent::settings_file::SettingsFile;
use tv_agent::signals::{self, Signal};
use tv_agent::store::Online;
use tv_agent::{
    displays, folder_games, programs, prove_during_game, prove_return, prove_round_trip,
    prove_screens, prove_tv, system,
};
use tv_core::displays::{Display, Mode};
use tv_core::settings::Settings;
use tv_core::steam;

const USAGE: &str = "\
tv-agent [--data <folder>] [--steam <folder>] [--games <folder>] [--programs <folder>] \
[--only <id>] [--offline] [--log <file>] [--pad <file>] [--background] \
[--display <file>] [--mode <width>x<height>@<hz>]
tv-agent --quit
tv-agent list [--art] [--all]
tv-agent displays [--auto <number> <on|off>] [--data <folder>]
tv-agent prove-return --case <game-end|game-end-covered|game-running> --runs <n> --log <file>
tv-agent prove-round-trip --case <steam|folder|slow|minimized|crash|timeout|resume> --runs <n> --log <file>
tv-agent prove-during-game --case <tap|other|full-screen|exit|close|asks|ignores|hangs|switch|\
switch-no|switch-stuck|gap|freezes|ghost|crashes|steam-window> --runs <n> --log <file>
tv-agent prove-during-game --case real --game <id> --log <file>
tv-agent prove-during-game --case big-picture --log <file>
tv-agent prove-round-trip --case real --game steam-<id> --log <file>
tv-agent prove-tv --case <off|connect|exit|blink|behind|leave|game|game-mode|game-first|crash|\
mouse|awake> --runs <n> --log <file>
tv-agent prove-screens --case <settings|choose|search|add|first-use|hide> --runs <n> --log <file>";

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let [command, window] = args.as_slice()
        && command == "bring-back"
    {
        return prove_return::bring_back(window.parse()?);
    }
    if let [command, key, pid] = args.as_slice()
        && command == "press-key"
    {
        prove_round_trip::press_key(key.parse()?, pid.parse()?);
        return Ok(());
    }
    if args.first().is_some_and(|command| command == "left-click") {
        prove_return::left_click();
        return Ok(());
    }
    if args.first().is_some_and(|command| command == "list") {
        if args.iter().any(|arg| arg == "--all") {
            // Their names are nobody else's business, and this output may be shared.
            println!("{} programs", programs::found(None).len());
        }
        list(args.iter().any(|arg| arg == "--art"));
        return Ok(());
    }
    let value = |name: &str| {
        let at = args.iter().position(|arg| arg == name)?;
        args.get(at + 1).map(String::as_str)
    };
    if args.first().is_some_and(|command| command == "displays") {
        let data = value("--data").map(PathBuf::from);
        let data = data.map_or_else(launcher::data_folder, Ok)?;
        let change = match args.iter().position(|arg| arg == "--auto") {
            Some(at) => match (args.get(at + 1).map(|it| it.parse()), args.get(at + 2)) {
                (Some(Ok(number)), Some(on)) if on == "on" || on == "off" => {
                    Some((number, on == "on"))
                }
                _ => return Err(USAGE.into()),
            },
            None => None,
        };
        return displays(&data, change);
    }
    if args.iter().any(|arg| arg == "--quit") {
        return match signals::send(Signal::Quit) {
            true => Ok(()),
            false => Err("the launcher is not running".into()),
        };
    }
    // Without a command, this is the launcher itself.
    if args.first().is_none_or(|first| first.starts_with("--")) {
        let folder = |name: &str| value(name).map(PathBuf::from);
        let data = folder("--data").map_or_else(launcher::data_folder, Ok)?;
        return launcher::run(Options {
            steam: folder("--steam").or_else(system::steam_folder),
            games: folder("--games").map_or_else(folder_games::roots, |games| vec![games]),
            programs: folder("--programs"),
            only: value("--only").map(str::to_owned),
            pad: folder("--pad"),
            background: args.iter().any(|arg| arg == "--background"),
            display: folder("--display"),
            mode: value("--mode")
                .map(|it| Mode::parse(it).ok_or(USAGE))
                .transpose()?,
            offline: args.iter().any(|arg| arg == "--offline"),
            log: folder("--log").unwrap_or_else(|| data.join("agent.log")),
            data,
        });
    }
    if let (Some("prove-during-game"), Some(case), game, Some(log)) = (
        args.first().map(String::as_str),
        value("--case"),
        value("--game"),
        value("--log"),
    ) {
        match (case, game) {
            ("real", Some(game)) => return prove_during_game::run_real(game, Path::new(log)),
            ("big-picture", _) => return prove_during_game::run_big_picture(Path::new(log)),
            _ => {}
        }
    }
    if let (Some("prove-round-trip"), Some("real"), Some(game), Some(log)) = (
        args.first().map(String::as_str),
        value("--case"),
        value("--game"),
        value("--log"),
    ) {
        return prove_round_trip::run_real(game, Path::new(log));
    }
    let runs = value("--runs").and_then(|runs| runs.parse().ok());
    let (Some(command), Some(case), Some(runs), Some(log)) =
        (args.first(), value("--case"), runs, value("--log"))
    else {
        return Err(USAGE.into());
    };
    let log = Path::new(log);
    if command == "prove-during-game" {
        let case = prove_during_game::Case::parse(case).ok_or(USAGE)?;
        return prove_during_game::run(case, runs, log);
    }
    if command == "prove-screens" {
        let case = prove_screens::Case::parse(case).ok_or(USAGE)?;
        return prove_screens::run(case, runs, log);
    }
    if command == "prove-tv" {
        let case = prove_tv::Case::parse(case).ok_or(USAGE)?;
        return prove_tv::run(case, runs, log);
    }
    let return_case = prove_return::Case::parse(case);
    let trip_case = prove_round_trip::Case::parse(case);
    match (command.as_str(), return_case, trip_case) {
        ("prove-return", Some(case), _) => prove_return::run(case, runs, log),
        ("prove-round-trip", _, Some(case)) => prove_round_trip::run(case, runs, log),
        _ => Err(USAGE.into()),
    }
}

/// Shows the displays that Windows knows, after turning the automatic start of one on or off.
fn displays(data: &Path, change: Option<(usize, bool)>) -> Result<(), Box<dyn Error>> {
    let file = SettingsFile::new(data.join(launcher::SETTINGS));
    let active: Vec<Display> = displays::active()?
        .into_iter()
        .map(|screen| screen.display)
        .collect();
    let others = displays::remembered()
        .into_iter()
        .map(|(id, name)| Display {
            id,
            name,
            ..Display::default()
        });
    let others: Vec<Display> = active.iter().cloned().chain(others).collect();
    let meet = |settings: &mut Settings| {
        for display in &others {
            settings.meet(display);
        }
    };
    let mut settings = file.read();
    meet(&mut settings);
    if let Some((number, on)) = change {
        let known = number.checked_sub(1);
        let known = known.and_then(|index| settings.displays.get(index));
        let id = known
            .ok_or("there is no display with this number")?
            .id
            .clone();
        std::fs::create_dir_all(data)?;
        settings = file.change(|settings| {
            meet(settings);
            let known = settings.displays.iter_mut().find(|known| known.id == id);
            known.into_iter().for_each(|known| known.auto = on);
        })?;
    }
    for (index, known) in settings.displays.iter().enumerate() {
        let is_active = active.iter().any(|display| display.id == known.id);
        println!(
            "{} | {} | connected: {is_active} | opens by itself: {}",
            index + 1,
            known.name,
            known.auto
        );
    }
    Ok(())
}

/// Shows the games found on this PC, and prepares their art in a temporary folder if asked to.
fn list(with_art: bool) {
    let steam = system::steam_folder();
    let mut games = steam.as_deref().map_or(Vec::new(), steam::installed);
    let others = folder_games::installed(&folder_games::roots());
    games.extend(others.iter().map(|found| found.game.clone()));
    steam::sort(&mut games);
    let data = std::env::temp_dir().join("tv-launcher-list");
    let library = Library::new(data, steam, Box::new(Online::default()));
    for game in games {
        println!(
            "{} | {} | {:?} | {:?}",
            game.id, game.name, game.minutes, game.last_played
        );
        if with_art {
            let names = others.iter().find(|other| other.game.id == game.id);
            let names = names.map_or(&[][..], |found| &found.names);
            println!("{:#?}", library.prepare(&game, names));
        }
    }
}
