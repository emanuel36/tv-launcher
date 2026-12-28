use std::error::Error;
use std::path::Path;

use tv_agent::prove_return::{self, Case};
use tv_agent::{folder_games, system};
use tv_core::steam;

const USAGE: &str =
    "tv-agent prove-return --case <game-end|game-end-covered|game-running> --runs <n> --log <file>";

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
        list();
        return Ok(());
    }
    let value = |name: &str| {
        let at = args.iter().position(|arg| arg == name)?;
        args.get(at + 1).map(String::as_str)
    };
    let case = value("--case").and_then(Case::parse);
    let runs = value("--runs").and_then(|runs| runs.parse().ok());
    match (args.first().map(String::as_str), case, runs, value("--log")) {
        (Some("prove-return"), Some(case), Some(runs), Some(log)) => {
            prove_return::run(case, runs, Path::new(log))
        }
        _ => Err(USAGE.into()),
    }
}

/// Shows the games found on this PC.
fn list() {
    let mut games = system::steam_folder().map_or(Vec::new(), |steam| steam::installed(&steam));
    let others = folder_games::installed(&folder_games::roots());
    games.extend(others.into_iter().map(|found| found.game));
    steam::sort(&mut games);
    for game in games {
        println!(
            "{} | {} | {:?} | {:?}",
            game.id, game.name, game.minutes, game.last_played
        );
    }
}
