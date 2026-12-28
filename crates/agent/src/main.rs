use std::error::Error;
use std::path::{Path, PathBuf};

use tv_agent::art::Library;
use tv_agent::launcher::{self, Options};
use tv_agent::prove_return::{self, Case};
use tv_agent::store::Online;
use tv_agent::{folder_games, system};
use tv_core::steam;

const USAGE: &str = "\
tv-agent [--data <folder>] [--steam <folder>] [--games <folder>] [--only <id>] [--offline] \
[--log <file>]
tv-agent list [--art]
tv-agent prove-return --case <game-end|game-end-covered|game-running> --runs <n> --log <file>";

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let [command, window] = args.as_slice()
        && command == "bring-back"
    {
        return prove_return::bring_back(window.parse()?);
    }
    if args.first().is_some_and(|command| command == "left-click") {
        prove_return::left_click();
        return Ok(());
    }
    if args.first().is_some_and(|command| command == "list") {
        list(args.iter().any(|arg| arg == "--art"));
        return Ok(());
    }
    let value = |name: &str| {
        let at = args.iter().position(|arg| arg == name)?;
        args.get(at + 1).map(String::as_str)
    };
    // Without a command, this is the launcher itself.
    if args.first().is_none_or(|first| first.starts_with("--")) {
        let folder = |name: &str| value(name).map(PathBuf::from);
        let data = folder("--data").map_or_else(launcher::data_folder, Ok)?;
        return launcher::run(Options {
            steam: folder("--steam").or_else(system::steam_folder),
            games: folder("--games").map_or_else(folder_games::roots, |games| vec![games]),
            only: value("--only").map(str::to_owned),
            offline: args.iter().any(|arg| arg == "--offline"),
            log: folder("--log").unwrap_or_else(|| data.join("agent.log")),
            data,
        });
    }
    let case = value("--case").and_then(Case::parse);
    let runs = value("--runs").and_then(|runs| runs.parse().ok());
    match (args.first().map(String::as_str), case, runs, value("--log")) {
        (Some("prove-return"), Some(case), Some(runs), Some(log)) => {
            prove_return::run(case, runs, Path::new(log))
        }
        _ => Err(USAGE.into()),
    }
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
