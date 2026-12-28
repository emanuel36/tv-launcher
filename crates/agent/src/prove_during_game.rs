//! Proves on this PC what the controller does during a game (checks D4 to D6): the launcher comes
//! over it, goes back to it, closes it and changes to another. The controller is a file that only
//! the launcher reads, and the games are the fake ones of `examples/fake_window.rs`.

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::thread::sleep;
use std::time::{Duration, Instant};

use tv_core::gesture::{GUIDE, MENU, VIEW};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

use crate::foreground::{all_windows, foreground, main_window, process_of, size_on_screen};
use crate::processes::pids_in_folder;
use crate::prove_round_trip::{self as trip, Stage};

/// What the fake game does when it gets one of these messages.
pub const ANSWER_YES: u32 = WM_APP;
pub const ANSWER_NO: u32 = WM_APP + 1;
/// Opens another program over it, in a window or in full screen.
pub const OPEN_WINDOW: u32 = WM_APP + 2;
pub const OPEN_FULL_SCREEN: u32 = WM_APP + 3;
/// Where the fake game writes the keys that it gets, next to it.
pub const KEYS: &str = "keys.txt";
/// While this file is next to the fake Steam, it shows a window for 3 s before each game.
pub const STEAM_WINDOW: &str = "window.txt";

const A: u16 = 0x1000;
const B: u16 = 0x2000;
const DOWN: u16 = 0x0002;
const RIGHT: u16 = 0x0008;

const SECOND: Duration = Duration::from_secs(1);
const GAME_OPENS: Duration = Duration::from_secs(10);
/// The launcher waits 5 s to be sure that a game ended.
const BACK: Duration = Duration::from_secs(7);
/// The launcher says that a game did not close after 10 s.
const STUCK: Duration = Duration::from_secs(12);
/// A game that asked something no longer leads to the next one after this.
const FORGOTTEN: Duration = Duration::from_secs(61);

type Outcome<T> = Result<T, Box<dyn Error>>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Case {
    /// A tap brings the launcher, and another goes back to the game.
    Tap,
    /// The same with a window of another program over the game.
    Other,
    /// Another program is in full screen, so only Menu + View brings the launcher.
    FullScreen,
    /// The user leaves the launcher with the game open.
    Exit,
    Close,
    /// The game asks something before it closes.
    Asks,
    /// The game answers Windows, but does not close.
    Ignores,
    Hangs,
    /// Closes a game and opens another.
    Switch,
    /// The same, but the first one asks and the user stays in it.
    SwitchNo,
    /// Steam shows a window while the game opens.
    SteamWindow,
}

impl Case {
    pub fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "tap" => Self::Tap,
            "other" => Self::Other,
            "full-screen" => Self::FullScreen,
            "exit" => Self::Exit,
            "close" => Self::Close,
            "asks" => Self::Asks,
            "ignores" => Self::Ignores,
            "hangs" => Self::Hangs,
            "switch" => Self::Switch,
            "switch-no" => Self::SwitchNo,
            "steam-window" => Self::SteamWindow,
            _ => return None,
        })
    }

    /// What the fake games are told to do.
    fn game_args(self) -> &'static str {
        match self {
            Self::Exit => "--game --seconds 10",
            Self::Asks | Self::SwitchNo => "--game --seconds 300 --confirm-close",
            Self::Ignores => "--game --seconds 300 --ignore-close",
            Self::Hangs => "--game --seconds 300 --hang",
            _ => "--game --seconds 300",
        }
    }
}

/// Runs the proof and writes one line for each run, ending with `RESULT <ok>/<runs>`.
pub fn run(case: Case, runs: u32, log: &Path) -> Outcome<()> {
    let (root, games, mut command) = trip::fakes(case.game_args())?;
    let pad = root.join("pad.txt");
    fs::write(&pad, "0000")?;
    command.arg("--pad").arg(&pad);
    if !matches!(case, Case::Switch | Case::SwitchNo) {
        command.args(["--only", "steam-10"]);
    }
    if case == Case::SteamWindow {
        fs::write(root.join("steam").join(STEAM_WINDOW), "")?;
    }
    let stage = Stage::start(trip::Case::Steam, &mut command, &root, &games[0], log)?;
    let mut proof = Proof {
        case,
        stage,
        games,
        pad,
        steam: root.join("steam"),
    };
    let outcome = proof.play(runs);
    if let Err(error) = &outcome {
        proof.stage.log(&format!("ERROR {error}"))?;
    }
    proof.close_all();
    outcome
}

struct Proof {
    case: Case,
    stage: Stage,
    games: [PathBuf; 2],
    pad: PathBuf,
    steam: PathBuf,
}

impl Proof {
    fn play(&mut self, runs: u32) -> Outcome<()> {
        self.stage.log(&format!("CASE {:?}", self.case))?;
        self.stage.wait_for_ui()?;
        // The launcher ignores the Xbox button just after a controller connects.
        sleep(4 * SECOND);
        let mut ok = 0;
        for run in 1..=runs {
            self.stage.wait_for_ui()?;
            sleep(SECOND);
            let mut failed = Vec::new();
            for (step, is_ok) in self.play_once()? {
                self.stage.log(&format!("  {step}: {is_ok}"))?;
                if !is_ok {
                    failed.push(step);
                }
            }
            // A key could reach the anti-cheat of a real game.
            if self.games.iter().any(|game| game.join(KEYS).exists()) {
                failed.push("no key in the game");
            }
            ok += u32::from(failed.is_empty());
            self.stage.log(&match failed.is_empty() {
                true => format!("RUN {run} OK"),
                false => format!("RUN {run} FAILED {failed:?}"),
            })?;
            self.close_all();
            // The next one starts with the launcher in front, and sure that the game ended.
            let is_back = |stage: &Stage| {
                let log = stage.agent_log();
                let is_over = log.matches(" open ").count() == log.matches(" ended after ").count();
                Ok(is_over && is_ui_in_front(stage)?)
            };
            self.stage.wait_until(BACK, is_back)?;
        }
        self.stage.log(&format!("RESULT {ok}/{runs}"))
    }

    /// Plays the case once, and returns its steps with whether each one went well.
    fn play_once(&mut self) -> Outcome<Vec<(&'static str, bool)>> {
        if self.case == Case::SteamWindow {
            return self.watch_steam();
        }
        let mut steps = vec![("the game opens", self.open_game()?)];
        match self.case {
            Case::Tap => {
                steps.push(("the launcher comes", self.tap_for_ui()?));
                sleep(SECOND);
                self.press(GUIDE)?;
                steps.push(("the game is back", self.is_game_back()?));
            }
            Case::Other => {
                self.post(OPEN_WINDOW)?;
                let covered = self.stage.wait_until(3 * SECOND, is_covered)?;
                steps.push(("another window is in front", covered));
                steps.push(("the launcher comes", self.tap_for_ui()?));
            }
            Case::FullScreen => {
                self.post(OPEN_FULL_SCREEN)?;
                let covered = self.stage.wait_until(3 * SECOND, is_covered)?;
                steps.push(("another program is in front", covered));
                self.press(GUIDE)?;
                let came = self.stage.wait_until(2 * SECOND, is_ui_in_front)?;
                steps.push(("a tap does nothing", !came));
                self.hold(MENU | VIEW, Duration::from_millis(1200))?;
                let came = self.stage.wait_until(SECOND, is_ui_in_front)?;
                steps.push(("Menu + View brings the launcher", came));
            }
            Case::Exit => self.exit(&mut steps)?,
            Case::Close => {
                self.choose_close(&mut steps)?;
                steps.push(("the game ends", self.ends(3 * SECOND)?));
                steps.push(("the time is saved", self.is_saved()?));
                steps.push(("the launcher is in front", is_ui_in_front(&self.stage)?));
            }
            Case::Asks => {
                self.choose_close(&mut steps)?;
                steps.push(("the question is in front", self.is_asked()?));
                self.post(ANSWER_YES)?;
                steps.push(("the game ends", self.ends(3 * SECOND)?));
                let came = self.stage.wait_until(BACK, is_ui_in_front)?;
                steps.push(("the launcher comes", came));
            }
            Case::Ignores | Case::Hangs => {
                self.choose_close(&mut steps)?;
                let frozen = self.case == Case::Hangs;
                let line = format!("the game did not close, frozen: {frozen}");
                let told = self.stage.wait_until(STUCK, |stage| {
                    Ok(stage.agent_log().contains(&line) && is_ui_in_front(stage)?)
                })?;
                steps.push(("the launcher says so", told));
                sleep(SECOND);
                // The first option is to wait, and the last to force it.
                for _ in 0..if frozen { 1 } else { 2 } {
                    self.press(DOWN)?;
                }
                self.press(A)?;
                steps.push(("the game is ended", self.ends(2 * SECOND)?));
                steps.push(("the time is saved", self.is_saved()?));
                steps.push(("the launcher is in front", is_ui_in_front(&self.stage)?));
            }
            Case::Switch => {
                self.choose_switch(&mut steps)?;
                let opened = self.is_other_in_front(&mut steps)?;
                steps.push(("the other game opens", opened));
            }
            Case::SwitchNo => {
                self.choose_switch(&mut steps)?;
                steps.push(("the question is in front", self.is_asked()?));
                self.post(ANSWER_NO)?;
                sleep(FORGOTTEN);
                steps.push(("the game stays", self.stage.is_game_in_front()?));
                self.close_all();
                let came = self.stage.wait_until(BACK, is_ui_in_front)?;
                steps.push(("the launcher comes", came));
                sleep(3 * SECOND);
                steps.push(("no other game opens", self.running().is_none()));
            }
            Case::SteamWindow => {}
        }
        Ok(steps)
    }

    /// Exits the launcher over the game, which goes on, and calls it back afterwards.
    fn exit(&mut self, steps: &mut Vec<(&'static str, bool)>) -> Outcome<()> {
        let before = self.stage.played();
        steps.push(("the launcher comes", self.tap_for_ui()?));
        sleep(SECOND / 2);
        // Leaves the menu of the game, opens the one of the launcher and chooses to exit.
        for button in [B, B, A] {
            self.press(button)?;
        }
        let closed = |stage: &Stage| Ok(stage.ui()?.is_none());
        steps.push((
            "the launcher closes",
            self.stage.wait_until(3 * SECOND, closed)?,
        ));
        steps.push(("the game goes on", self.running().is_some()));
        steps.push(("the game ends", self.ends(2 * GAME_OPENS)?));
        let saved = |stage: &Stage| Ok(stage.played() != before);
        steps.push(("the time is saved", self.stage.wait_until(BACK, saved)?));
        let opened = |stage: &Stage| Ok(stage.ui()?.is_some());
        steps.push((
            "it stays closed",
            !self.stage.wait_until(3 * SECOND, opened)?,
        ));
        self.press(GUIDE)?;
        let came = self.stage.wait_until(3 * SECOND, is_ui_in_front)?;
        steps.push(("a tap opens it", came));
        Ok(())
    }

    /// Opens a game while Steam shows its window, which must never be over the launcher.
    fn watch_steam(&mut self) -> Outcome<Vec<(&'static str, bool)>> {
        self.press(A)?;
        let start = Instant::now();
        let (mut seen, mut over) = (0, 0);
        let mut opened = false;
        while !opened && start.elapsed() < GAME_OPENS {
            let steam = pids_in_folder(&self.steam)?;
            let games = self.stage.game_pids()?;
            let ui = self.stage.ui()?;
            // From the top to the bottom.
            let order: Vec<u32> = all_windows()
                .into_iter()
                .filter(|window| size_on_screen(*window).0.0 > 100)
                .map(process_of)
                .collect();
            let place = |wanted: &dyn Fn(u32) -> bool| order.iter().position(|pid| wanted(*pid));
            let steam_place = place(&|pid| steam.contains(&pid) && !games.contains(&pid));
            if let (Some(steam), Some(ui)) = (steam_place, place(&|pid| Some(pid) == ui)) {
                seen += 1;
                over += u32::from(steam < ui);
            }
            opened = self.stage.is_game_in_front()?;
            sleep(Duration::from_millis(10));
        }
        // The launcher looks at the game twice a second, and only then stops covering.
        let start = Instant::now();
        while !self.is_game_on_top()? && start.elapsed() < SECOND {
            sleep(Duration::from_millis(20));
        }
        self.stage
            .log(&format!("  window of Steam seen {seen} times, {over} over"))?;
        Ok(vec![
            ("the window of Steam shows", seen > 20),
            ("it is never over the launcher", over == 0),
            ("the game opens", opened),
            ("the game is above the launcher", self.is_game_on_top()?),
        ])
    }

    /// Opens the selected game and waits until it is in front.
    fn open_game(&mut self) -> Outcome<bool> {
        self.press(A)?;
        let games = self.games.clone();
        let is_open = |_: &Stage| {
            let front = process_of(foreground());
            for game in &games {
                if pids_in_folder(game)?.contains(&front) {
                    return Ok(true);
                }
            }
            Ok(false)
        };
        let is_open = self.stage.wait_until(GAME_OPENS, is_open)?;
        if let Some(game) = self.running() {
            self.stage.game = game;
        }
        // Some time to be noticed as a running game.
        sleep(3 * SECOND / 2);
        Ok(is_open && self.stage.is_game_in_front()?)
    }

    /// From the game to the launcher.
    fn tap_for_ui(&mut self) -> Outcome<bool> {
        self.press(GUIDE)?;
        let start = Instant::now();
        let came = self.stage.wait_until(SECOND, is_ui_in_front)?;
        let time = start.elapsed().as_millis();
        self.stage.log(&format!("  the launcher took {time} ms"))?;
        Ok(came)
    }

    fn is_game_back(&mut self) -> Outcome<bool> {
        let start = Instant::now();
        let back = self
            .stage
            .wait_until(SECOND, |stage| stage.is_game_in_front())?;
        let time = start.elapsed().as_millis();
        self.stage.log(&format!("  the game took {time} ms"))?;
        Ok(back && self.is_game_on_top()?)
    }

    /// Whether the large window of the game is above that of the launcher.
    fn is_game_on_top(&self) -> Outcome<bool> {
        let (games, ui) = (self.stage.game_pids()?, self.stage.ui()?);
        let first = all_windows().into_iter().map(process_of);
        let first = first
            .into_iter()
            .find(|pid| games.contains(pid) || Some(*pid) == ui);
        Ok(first.is_some_and(|pid| games.contains(&pid)))
    }

    /// Calls the launcher, chooses to close the game and confirms.
    fn choose_close(&mut self, steps: &mut Vec<(&'static str, bool)>) -> Outcome<()> {
        steps.push(("the launcher comes", self.tap_for_ui()?));
        sleep(SECOND / 2);
        for button in [DOWN, A, DOWN, A] {
            self.press(button)?;
        }
        Ok(())
    }

    /// Calls the launcher, chooses the other game and to close this one for it.
    fn choose_switch(&mut self, steps: &mut Vec<(&'static str, bool)>) -> Outcome<()> {
        steps.push(("the launcher comes", self.tap_for_ui()?));
        sleep(SECOND / 2);
        for button in [B, RIGHT, A, DOWN, A] {
            self.press(button)?;
            sleep(SECOND / 5);
        }
        Ok(())
    }

    /// Waits for the other game, which may only start after the first one ended.
    fn is_other_in_front(&mut self, steps: &mut Vec<(&'static str, bool)>) -> Outcome<bool> {
        let first = self.stage.game.clone();
        let other = self.games.iter().find(|game| **game != first);
        let other = other.ok_or("there is no other game")?.clone();
        let mut overlap = false;
        let start = Instant::now();
        while start.elapsed() < BACK + GAME_OPENS {
            let others = pids_in_folder(&other)?;
            overlap |= !others.is_empty() && !pids_in_folder(&first)?.is_empty();
            if others.contains(&process_of(foreground())) {
                self.stage.game = other;
                steps.push(("only after the first ended", !overlap));
                sleep(SECOND);
                return self.stage.is_game_in_front();
            }
            sleep(Duration::from_millis(20));
        }
        Ok(false)
    }

    fn is_asked(&mut self) -> Outcome<bool> {
        self.stage.wait_until(2 * SECOND, |stage| {
            let front = foreground();
            let is_small = size_on_screen(front).0.0 == QUESTION_WIDTH;
            Ok(is_small && stage.game_pids()?.contains(&process_of(front)))
        })
    }

    fn ends(&mut self, limit: Duration) -> Outcome<bool> {
        self.stage
            .wait_until(limit, |stage| Ok(stage.game_pids()?.is_empty()))
    }

    /// Whether the agent says that the game ended, which it does after saving its time.
    fn is_saved(&mut self) -> Outcome<bool> {
        let before = self.stage.agent_log().matches(" ended after ").count();
        let is_ended =
            |stage: &Stage| Ok(stage.agent_log().matches(" ended after ").count() > before);
        self.stage.wait_until(BACK, is_ended)
    }

    /// The game that has processes now.
    fn running(&self) -> Option<PathBuf> {
        let is_open = |game: &&PathBuf| pids_in_folder(game).is_ok_and(|pids| !pids.is_empty());
        self.games.iter().find(is_open).cloned()
    }

    fn press(&self, buttons: u16) -> Outcome<()> {
        self.hold(buttons, Duration::from_millis(80))
    }

    fn hold(&self, buttons: u16, time: Duration) -> Outcome<()> {
        fs::write(&self.pad, format!("{buttons:04x}"))?;
        sleep(time);
        fs::write(&self.pad, "0000")?;
        sleep(Duration::from_millis(80));
        Ok(())
    }

    /// Sends a message to the fake game, which acts on it.
    fn post(&self, message: u32) -> Outcome<()> {
        let window: HWND = main_window(&self.stage.game_pids()?).ok_or("the game has no window")?;
        unsafe { PostMessageW(Some(window), message, WPARAM(0), LPARAM(0))? };
        Ok(())
    }

    /// Ends the fake games and what they opened.
    fn close_all(&self) {
        let cover = self.steam.with_file_name(trip::COVER);
        for folder in self.games.iter().chain([&cover]) {
            for pid in pids_in_folder(folder).unwrap_or_default() {
                // It may have closed by itself meanwhile.
                let _ = trip::end(pid);
            }
        }
    }
}

/// Width of the window where the fake game asks something.
pub const QUESTION_WIDTH: i32 = 640;

fn is_ui_in_front(stage: &Stage) -> Outcome<bool> {
    let ui = stage.ui()?;
    Ok(ui.is_some() && ui == Some(process_of(foreground())))
}

/// Whether the program over the game is in front.
fn is_covered(stage: &Stage) -> Outcome<bool> {
    Ok(stage.cover_pids()?.contains(&process_of(foreground())))
}
