//! Proves on this PC what the controller does during a game (checks D4 to D6): the launcher comes
//! over it, goes back to it, closes it and changes to another. The controller is a file that only
//! the launcher reads, and the games are the fake ones of `examples/fake_window.rs`.

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread::sleep;
use std::time::{Duration, Instant};

use tv_core::gesture::{GUIDE, MENU, VIEW};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

use crate::foreground::{
    all_windows, foreground, is_full_screen, main_window, minimize, process_of, restore,
    size_on_screen,
};
use crate::processes::{pids_in_folder, program_name};
use crate::prove_round_trip::{self as trip, Stage};
use crate::prove_tv::{click, touch};
use crate::system;

/// What the fake game does when it gets one of these messages.
pub const ANSWER_YES: u32 = WM_APP;
pub const ANSWER_NO: u32 = WM_APP + 1;
/// Opens another program over it, in a window or in full screen.
pub const OPEN_WINDOW: u32 = WM_APP + 2;
pub const OPEN_FULL_SCREEN: u32 = WM_APP + 3;
/// Hides its window for a moment.
pub const HIDE: u32 = WM_APP + 5;
pub const HIDDEN: Duration = Duration::from_millis(200);
/// Stops answering Windows.
pub const FREEZE: u32 = WM_APP + 4;
/// Where the fake game writes the keys that it gets, next to it.
pub const KEYS: &str = "keys.txt";
/// While this file is next to the fake Steam, it shows a window for 3 s before each game.
pub const STEAM_WINDOW: &str = "window.txt";

const A: u16 = 0x1000;
const B: u16 = 0x2000;
const DOWN: u16 = 0x0002;
const RIGHT: u16 = 0x0008;

const SECOND: Duration = Duration::from_secs(1);
/// How long the buttons are held, for a tap and for Menu + View.
const PRESS: Duration = Duration::from_millis(80);
const HOLD: Duration = Duration::from_millis(1200);
/// The limit for a real game leaves time to see the message that shows after 60 s.
const REAL_OPENS: Duration = Duration::from_secs(75);
const REAL_PLAY: Duration = Duration::from_secs(20);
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
    /// The first one stays open, and the user goes back to it without the launcher.
    SwitchStuck,
    /// The game has no window for a moment, soon after it opens, and then takes the front back.
    Gap,
    /// The game stops answering while it is in front.
    Freezes,
    /// The same, after a click that makes Windows put a window of its own in its place.
    Ghost,
    /// The interface fails more times than it is opened again.
    Crashes,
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
            "switch-stuck" => Self::SwitchStuck,
            "gap" => Self::Gap,
            "freezes" => Self::Freezes,
            "ghost" => Self::Ghost,
            "crashes" => Self::Crashes,
            "steam-window" => Self::SteamWindow,
            _ => return None,
        })
    }

    /// What the fake games are told to do.
    fn game_args(self) -> &'static str {
        match self {
            Self::Exit => "--game --seconds 10",
            Self::Asks | Self::SwitchNo => "--game --seconds 300 --confirm-close",
            Self::Ignores | Self::SwitchStuck => "--game --seconds 300 --ignore-close",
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
    if !matches!(case, Case::Switch | Case::SwitchNo | Case::SwitchStuck) {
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

/// Opens one of the games of this PC, calls the launcher over it, goes back to it and closes it, as
/// a user does. The game never gets the controller nor a key, so it stays on its first screens.
pub fn run_real(id: &str, log: &Path) -> Outcome<()> {
    let (mut stage, pad) = Stage::open_real(id, log, true)?;
    let outcome = RealGame {
        stage: &mut stage,
        pad,
    }
    .play();
    if let Err(error) = &outcome {
        stage.log(&format!("ERROR {error}"))?;
    }
    outcome
}

/// Opens Big Picture, where a tap belongs to Steam, and brings the launcher with Menu + View.
pub fn run_big_picture(log: &Path) -> Outcome<()> {
    let steam = system::steam_folder().ok_or("Steam is not installed")?;
    let ask = |address: &str| {
        let mut command = Command::new(steam.join("steam.exe"));
        command.arg(address).spawn().map(drop)
    };
    let (root, games, mut command) = trip::fakes("--game --seconds 60")?;
    let pad = root.join("pad.txt");
    fs::write(&pad, "0000")?;
    command.arg("--pad").arg(&pad);
    let mut stage = Stage::start(trip::Case::Steam, &mut command, &root, &games[0], log)?;
    stage.wait_for_ui()?;
    sleep(4 * SECOND);
    ask("steam://open/bigpicture")?;
    let is_open = |_: &Stage| {
        let front = foreground();
        let name = program_name(process_of(front)).unwrap_or_default();
        Ok(name.to_lowercase().starts_with("steam") && is_full_screen(front))
    };
    let mut play = || -> Outcome<bool> {
        let opened = stage.wait_until(20 * SECOND, is_open)?;
        stage.log(&format!("Big Picture is in front: {opened}"))?;
        sleep(3 * SECOND);
        hold(&pad, GUIDE, PRESS)?;
        let came = stage.wait_until(2 * SECOND, is_ui_in_front)?;
        stage.log(&format!("a tap does nothing: {}", !came))?;
        hold(&pad, MENU | VIEW, HOLD)?;
        let brought = stage.wait_until(2 * SECOND, is_ui_in_front)?;
        stage.log(&format!("Menu + View brings the launcher: {brought}"))?;
        sleep(2 * SECOND);
        Ok(opened && !came && brought && is_ui_in_front(&stage)?)
    };
    let outcome = play();
    // Leaves Steam as it was, whatever happened.
    ask("steam://close/bigpicture")?;
    sleep(3 * SECOND);
    stage.log(&match &outcome {
        Ok(true) => "RESULT OK".to_owned(),
        Ok(false) => "RESULT FAILED".to_owned(),
        Err(error) => format!("ERROR {error}"),
    })?;
    outcome.map(drop)
}

struct RealGame<'a> {
    stage: &'a mut Stage,
    pad: PathBuf,
}

impl RealGame<'_> {
    fn play(&mut self) -> Outcome<()> {
        self.stage.wait_for_ui()?;
        // Time to list the game and to prepare its art.
        sleep(8 * SECOND);
        let mut failed = Vec::new();
        self.press(&[A])?;
        let start = Instant::now();
        let opened = self.stage.follow(REAL_OPENS, |stage| {
            let is_front = stage.game_pids()?.contains(&process_of(foreground()));
            Ok(is_front && stage.agent_log().contains("the game appeared"))
        })?;
        self.step("the game opens", opened, start, &mut failed)?;
        if opened {
            self.stage.follow(REAL_PLAY, |_| Ok(false))?;
            let start = Instant::now();
            self.press(&[GUIDE])?;
            let came = self.stage.wait_until(3 * SECOND, is_ui_in_front)?;
            self.step("the launcher comes", came, start, &mut failed)?;
            sleep(2 * SECOND);
            let start = Instant::now();
            // The first option is to resume.
            self.press(&[A])?;
            let back = self.stage.follow(5 * SECOND, |stage| {
                Ok(stage.game_pids()?.contains(&process_of(foreground())))
            })?;
            self.step("the game is back", back, start, &mut failed)?;
            self.stage.follow(REAL_PLAY / 2, |_| Ok(false))?;
            self.close(&mut failed)?;
        }
        self.end_left()?;
        let before = self.stage.agent_log().contains(" ended after ");
        let saved = |stage: &Stage| Ok(stage.agent_log().contains(" ended after "));
        let start = Instant::now();
        let saved = before || self.stage.wait_until(BACK, saved)?;
        self.step("the time is saved", saved, start, &mut failed)?;
        let start = Instant::now();
        let came = self.stage.wait_until(BACK, is_ui_in_front)?;
        self.step("the launcher is in front", came, start, &mut failed)?;
        self.stage.log(&match failed.is_empty() {
            true => "RESULT OK".to_owned(),
            false => format!("RESULT FAILED {failed:?}"),
        })
    }

    /// Closes the game from the menu, and forces it from there if it does not close.
    fn close(&mut self, failed: &mut Vec<&'static str>) -> Outcome<()> {
        let start = Instant::now();
        self.press(&[GUIDE])?;
        let came = self.stage.wait_until(3 * SECOND, is_ui_in_front)?;
        self.step("the launcher comes again", came, start, failed)?;
        sleep(SECOND);
        let start = Instant::now();
        self.press(&[DOWN, A, DOWN, A])?;
        self.stage.follow(STUCK, |stage| {
            let log = stage.agent_log();
            let is_told = log.contains("asks something") || log.contains("did not close");
            Ok(is_told || stage.game_pids()?.is_empty())
        })?;
        let log = self.stage.agent_log();
        if log.contains("did not close") {
            self.stage
                .log("it did not close, so the launcher forces it")?;
            sleep(SECOND);
            if !log.contains("frozen: true") {
                self.press(&[DOWN])?;
            }
            self.press(&[DOWN, A])?;
        }
        let ended = self
            .stage
            .follow(STUCK, |stage| Ok(stage.game_pids()?.is_empty()))?;
        self.step("the game ends", ended, start, failed)
    }

    /// Ends what is still open. It was never played, so there is no progress to lose.
    fn end_left(&mut self) -> Outcome<()> {
        for pid in self.stage.game_pids()? {
            let ended = trip::end(pid).is_ok();
            self.stage
                .log(&format!("a process was left, ended: {ended}"))?;
        }
        Ok(())
    }

    fn step(
        &mut self,
        name: &'static str,
        is_ok: bool,
        start: Instant,
        failed: &mut Vec<&'static str>,
    ) -> Outcome<()> {
        if !is_ok {
            failed.push(name);
        }
        let time = start.elapsed().as_secs_f32();
        self.stage
            .log(&format!("STEP {name}: {is_ok} after {time:.1} s"))
    }

    fn press(&self, buttons: &[u16]) -> Outcome<()> {
        buttons
            .iter()
            .try_for_each(|button| hold(&self.pad, *button, PRESS))
    }
}

/// Holds these buttons of the controller of the proof for a while.
pub(crate) fn hold(pad: &Path, buttons: u16, time: Duration) -> Outcome<()> {
    fs::write(pad, format!("{buttons:04x}"))?;
    sleep(time);
    fs::write(pad, "0000")?;
    sleep(PRESS);
    Ok(())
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
        match self.case {
            Case::SteamWindow => return self.watch_steam(),
            Case::Crashes => return self.crash(),
            _ => {}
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
                hold(&self.pad, MENU | VIEW, HOLD)?;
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
            Case::SwitchStuck => {
                self.choose_switch(&mut steps)?;
                let told = |stage: &Stage| Ok(stage.agent_log().contains("did not close"));
                steps.push(("the launcher says so", self.stage.wait_until(STUCK, told)?));
                // The launcher may have had to minimize the game to come over it.
                let game = main_window(&self.stage.game_pids()?).ok_or("the game closed")?;
                restore(game);
                sleep(SECOND);
                let ui = self.stage.ui()?.ok_or("the interface closed")?;
                minimize(main_window(&[ui]).ok_or("the interface has no window")?);
                let is_front = |stage: &Stage| stage.is_game_in_front();
                let back = self.stage.wait_until(3 * SECOND, is_front)?;
                steps.push(("the game is in front", back));
                sleep(2 * SECOND);
                steps.push(("the launcher comes", self.tap_for_ui()?));
                sleep(SECOND);
                // It is a running game again, so the first option is to resume.
                self.press(A)?;
                steps.push(("the game is back", self.is_game_back()?));
                self.close_all();
                let came = self.stage.wait_until(BACK, is_ui_in_front)?;
                steps.push(("the launcher comes after it", came));
                // Its end is only sure after 5 s, and another takes more to show.
                sleep(8 * SECOND);
                steps.push(("no other game opens", self.running().is_none()));
            }
            Case::Gap => {
                self.post(HIDE)?;
                let came = self.stage.wait_until(SECOND / 5, is_ui_in_front)?;
                steps.push(("the launcher is behind it", came));
                sleep(HIDDEN);
                let ui = self.stage.ui()?.ok_or("the interface closed")?;
                minimize(main_window(&[ui]).ok_or("the interface has no window")?);
                steps.push(("the game is back", self.is_game_back()?));
                sleep(2 * SECOND);
                steps.push(("the launcher comes", self.tap_for_ui()?));
                sleep(2 * SECOND);
                steps.push(("it stays", is_ui_in_front(&self.stage)?));
            }
            Case::Freezes | Case::Ghost => {
                self.post(FREEZE)?;
                sleep(SECOND);
                // After any input, Windows only lets the program in front give the front away.
                match self.case {
                    Case::Ghost if self.stage.is_game_in_front()? => click(),
                    _ => touch(),
                }
                // Windows takes 5 s to see it.
                sleep(6 * SECOND);
                steps.push(("the launcher comes", self.tap_for_ui()?));
                sleep(SECOND);
                for button in [DOWN, A, DOWN, A] {
                    self.press(button)?;
                }
                let line = "did not close, frozen: true";
                let told = |stage: &Stage| Ok(stage.agent_log().contains(line));
                steps.push(("the launcher says so", self.stage.wait_until(STUCK, told)?));
                sleep(SECOND);
                self.press(DOWN)?;
                self.press(A)?;
                steps.push(("the game is ended", self.ends(2 * SECOND)?));
            }
            Case::SteamWindow | Case::Crashes => {}
        }
        Ok(steps)
    }

    /// Ends the interface until it no longer opens by itself, and calls the launcher then.
    fn crash(&mut self) -> Outcome<Vec<(&'static str, bool)>> {
        for _ in 0..4 {
            let ui = self.stage.wait_for_ui()?;
            sleep(SECOND);
            trip::end(ui)?;
            self.stage
                .wait_until(SECOND, |stage| Ok(stage.ui()? != Some(ui)))?;
        }
        let opened = |stage: &Stage| Ok(stage.ui()?.is_some());
        let stays = !self.stage.wait_until(2 * SECOND, opened)?;
        self.press(GUIDE)?;
        let came = self.stage.wait_until(3 * SECOND, is_ui_in_front)?;
        Ok(vec![("it stays closed", stays), ("a tap opens it", came)])
    }

    /// Exits the launcher over the game, which goes on, and calls it back afterwards.
    fn exit(&mut self, steps: &mut Vec<(&'static str, bool)>) -> Outcome<()> {
        let before = self.stage.played();
        steps.push(("the launcher comes", self.tap_for_ui()?));
        sleep(SECOND / 2);
        // Leaves the menu of the game, opens the one of the launcher and chooses to exit.
        for button in [B, B, DOWN, DOWN, A] {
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
        hold(&self.pad, buttons, PRESS)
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

pub(crate) fn is_ui_in_front(stage: &Stage) -> Outcome<bool> {
    let ui = stage.ui()?;
    Ok(ui.is_some() && ui == Some(process_of(foreground())))
}

/// Whether the program over the game is in front.
fn is_covered(stage: &Stage) -> Outcome<bool> {
    Ok(stage.cover_pids()?.contains(&process_of(foreground())))
}
