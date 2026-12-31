//! Proves on this PC what the settings, choose games and add game do: a controller that only the
//! launcher sees goes through them, and what was saved is read after each change. The games are the
//! fake ones of `examples/fake_window.rs`.

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread::sleep;
use std::time::Duration;

use tv_core::displays::{Mode, Picture};
use tv_core::gesture::{GUIDE, MENU};
use tv_core::rows::Row;
use tv_core::settings::Settings;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::Storage::FileSystem::{
    DDD_EXACT_MATCH_ON_REMOVE, DDD_REMOVE_DEFINITION, DEFINE_DOS_DEVICE_FLAGS, DefineDosDeviceW,
    GetLogicalDrives,
};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, SetCursorPos, WM_CLOSE};
use windows::core::HSTRING;

use crate::browse;
use crate::displays;
use crate::foreground::{Asked, bring_to_front, foreground, main_window, restore, size_on_screen};
use crate::launcher::SETTINGS;
use crate::processes::{pids_in_folder, real_path};
use crate::prove_during_game::{hold, is_ui_in_front};
use crate::prove_return::FILE_NAME;
use crate::prove_round_trip::{self as trip, Stage};
use crate::settings_file::SettingsFile;
use crate::startup;
use crate::system;
use crate::tray::{self, Choice};

const DOWN: u16 = 0x0002;
const RIGHT: u16 = 0x0008;
const LB: u16 = 0x0100;
const RB: u16 = 0x0200;
const A: u16 = 0x1000;
const B: u16 = 0x2000;
const X: u16 = 0x4000;
const Y: u16 = 0x8000;

const PRESS: Duration = Duration::from_millis(80);
/// Time for the agent to answer what a button asked, such as the content of a folder.
const ANSWER: Duration = Duration::from_millis(400);
const SAVED: Duration = Duration::from_secs(3);
const CLOSES: Duration = Duration::from_secs(8);
const GAME_OPENS: Duration = Duration::from_secs(10);

/// In the registry, instead of the one of the installed launcher.
const NAME: &str = "TV Launcher proof";

const STEAM_ID: &str = "steam-10";

type Outcome<T> = Result<T, Box<dyn Error>>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Case {
    /// Every value of every row, and the automatic start of a display.
    Settings,
    /// Games are turned off and on, in two of the categories.
    Choose,
    /// A search finds a game that was not there before.
    Search,
    /// A program is found by its folders, added and opened.
    Add,
    /// Choose games opens by itself, only once.
    FirstUse,
    /// Every game is hidden, and one comes back.
    Hide,
    /// Each choice of the tray, with the messages that a click would send.
    Tray,
    /// The mouse takes the interface away, on a display that was not chosen.
    Mouse,
    /// The window is closed as the taskbar does, and stays closed until the user calls.
    Close,
    /// A picture is chosen for the only display, which goes back without an answer, stays with one,
    /// and lasts as long as the launcher is there.
    Picture,
}

impl Case {
    pub fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "settings" => Self::Settings,
            "choose" => Self::Choose,
            "search" => Self::Search,
            "add" => Self::Add,
            "first-use" => Self::FirstUse,
            "hide" => Self::Hide,
            "tray" => Self::Tray,
            "mouse" => Self::Mouse,
            "close" => Self::Close,
            "picture" => Self::Picture,
            _ => return None,
        })
    }
}

/// Runs the proof and writes one line for each run, ending with `RESULT <ok>/<runs>`.
pub fn run(case: Case, runs: u32, log: &Path) -> Outcome<()> {
    let mut text = format!("CASE {case:?}\n");
    let mut ok = 0;
    for run in 1..=runs {
        // Each one starts from a new folder.
        let outcome = Proof::open(case, log).and_then(|mut proof| proof.play());
        text += &fs::read_to_string(log).unwrap_or_default();
        text += &match outcome {
            Ok(()) => format!("RUN {run} OK\n"),
            Err(error) => format!("RUN {run} FAILED {error}\n"),
        };
        ok += u32::from(text.ends_with("OK\n"));
    }
    text += &format!("RESULT {ok}/{runs}\n");
    fs::write(log, text)?;
    Ok(())
}

struct Proof {
    case: Case,
    stage: Stage,
    command: Command,
    root: PathBuf,
    pad: PathBuf,
    settings: SettingsFile,
    folder_game: PathBuf,
    folder_id: String,
}

impl Proof {
    fn open(case: Case, log: &Path) -> Outcome<Self> {
        let (root, [_, folder_game], mut command) = trip::fakes("--game --seconds 300")?;
        let pad = root.join("pad.txt");
        fs::write(&pad, "0000")?;
        command.arg("--pad").arg(&pad).args(["--name", NAME]);
        let file = root.join("data").join(SETTINGS);
        let settings = SettingsFile::new(file.clone());
        let folder_id = settings.read().chosen.into_keys().next();
        if case == Case::FirstUse {
            // With an error, it is the same as a new one.
            fs::write(&file, "{ \"hdr\": flase }")?;
        }
        let stage = Stage::start(trip::Case::Folder, &mut command, &root, &folder_game, log)?;
        Ok(Self {
            case,
            stage,
            command,
            root,
            pad,
            settings,
            folder_game,
            folder_id: folder_id.ok_or("the fake game was not found")?,
        })
    }

    fn play(&mut self) -> Outcome<()> {
        self.wait_for_ui()?;
        match self.case {
            Case::Settings => self.change_settings(),
            Case::Choose => self.choose(),
            Case::Search => self.search(),
            Case::Add => self.add(),
            Case::FirstUse => self.first_use(),
            Case::Hide => self.hide(),
            Case::Tray => self.use_tray(),
            Case::Mouse => self.move_mouse(),
            Case::Close => self.close_window(),
            Case::Picture => self.choose_picture(),
        }
    }

    fn change_settings(&mut self) -> Outcome<()> {
        let before = self.settings.read();
        self.press(&[MENU])?;
        let mut category = Row::ALL[0].category();
        for row in Row::ALL {
            if row.category() != category {
                category = row.category();
                self.press(&[RB])?;
            }
            if row == Row::KnownDisplays {
                // The list, and the last row of the display.
                self.press(&[A, A, DOWN, DOWN, DOWN, DOWN])?;
                for is_on in [true, false] {
                    self.press(&[RIGHT])?;
                    self.expect("the automatic start of a display", move |settings| {
                        settings.displays.iter().any(|it| it.auto) == is_on
                    })?;
                }
                self.press(&[B, B])?;
            }
            // The controller of the proof does not tell its battery, so this one is not there.
            if row == Row::BatteryWarning {
                continue;
            }
            // It is not in the file, and has a proof of its own.
            let is_saved = row != Row::Startup;
            let count = if is_saved { row.values().len() } else { 0 };
            // Until it is back to where it was.
            for _ in 0..count {
                let next = (row.value(&self.settings.read()) + 1) % count;
                self.press(&[RIGHT])?;
                self.expect(&format!("{row:?} is {next}"), move |settings| {
                    row.value(settings) == next
                })?;
            }
            self.press(&[DOWN])?;
        }
        self.expect("everything is as before", move |settings| {
            *settings == before
        })?;
        // B leaves the settings, and then A is for the game.
        self.press(&[B, A])?;
        self.expect_game()
    }

    fn choose(&mut self) -> Outcome<()> {
        self.open_choose()?;
        let folder = self.folder_id.clone();
        for is_shown in [false, true] {
            self.press(&[A])?;
            self.expect_shown(&folder, is_shown)?;
        }
        self.press(&[RIGHT, A])?;
        self.expect_shown(STEAM_ID, false)?;
        // Alone in the category of Steam.
        self.press(&[RB, A])?;
        self.expect_shown(STEAM_ID, true)?;
        self.press(&[A])?;
        self.expect_shown(STEAM_ID, false)?;
        // The settings, and then the only game that is left.
        self.press(&[B, B, A])?;
        self.expect_game()
    }

    fn search(&mut self) -> Outcome<()> {
        self.open_choose()?;
        let game = self.root.join("games").join("New Game");
        self.make_game(&game)?;
        self.press(&[Y])?;
        sleep(2 * ANSWER);
        // New ones come first, though the name of this one is the last.
        self.press(&[A])?;
        let is_new = |id: &str| id.starts_with("pc-") && id.ends_with("new-game");
        self.expect("the new game is shown", move |settings| {
            settings.chosen.iter().any(|(id, on)| is_new(id) && *on)
        })
    }

    fn add(&mut self) -> Outcome<()> {
        let folder = self.root.join("drive");
        let game = folder.join("Added Game");
        self.make_game(&game)?;
        let drive = Drive::new(&folder)?;
        let drives = browse::list(None);
        let place = drives.iter().position(|it| it.path == drive.path());
        let place = place.ok_or("the drive of the proof is not listed")?;
        self.open_choose()?;
        self.press(&[X])?;
        self.press(&vec![DOWN; place])?;
        // The drive, the folder and the program.
        self.press(&[A, A, A])?;
        let program = drive.path().join("Added Game").join(FILE_NAME);
        self.expect("the program was added", move |settings| {
            settings.added == [program.clone()]
        })?;
        // Play now.
        self.press(&[A])?;
        self.stage.game = real_path(&game);
        self.expect_game()?;
        // Before the drive goes away.
        self.close_games();
        Ok(())
    }

    fn first_use(&mut self) -> Outcome<()> {
        let folder = self.folder_id.clone();
        if !self.root.join("data").join("settings.broken").is_file() {
            return Err("the file with an error was not kept".into());
        }
        let told = fs::read_to_string(self.root.join("data").join("agent.log"))?;
        if !told.contains("the settings had an error") {
            return Err("nobody told of the file with an error".into());
        }
        // Games without a store start off.
        self.press(&[A])?;
        self.expect_shown(&folder, true)?;
        self.press(&[B])?;
        self.expect("the first use is over", |settings| settings.is_set_up)?;
        self.stage.end_agent()?;
        if !self.stage.is_gone(Duration::from_secs(5))? {
            return Err("the interface stayed without the agent".into());
        }
        self.stage.start_again(&mut self.command)?;
        self.wait_for_ui()?;
        self.press(&[A])?;
        self.expect_game()
    }

    fn hide(&mut self) -> Outcome<()> {
        let folder = self.folder_id.clone();
        self.press(&[X, A])?;
        self.expect_shown(&folder, false)?;
        self.press(&[X, A])?;
        self.expect_shown(STEAM_ID, false)?;
        // Without games, the first option is to choose them.
        self.press(&[A, A])?;
        self.expect_shown(&folder, true)?;
        self.press(&[B, B, A])?;
        self.expect_game()
    }

    fn use_tray(&mut self) -> Outcome<()> {
        let folder = self.folder_id.clone();
        self.choose_in_tray(Choice::Settings)?;
        let before = self.settings.read();
        let delay = move |settings: &Settings| Row::Delay.value(settings);
        self.press(&[DOWN, RIGHT])?;
        self.expect("the settings opened", |it| delay(it) != delay(&before))?;
        self.choose_in_tray(Choice::ChooseGames)?;
        self.press(&[A])?;
        self.expect_shown(&folder, false)?;
        // After B, B and Down, Exit closes the interface.
        self.press(&[A, B, B, B, DOWN, DOWN, A])?;
        for choice in [Choice::ChooseGames, Choice::Open] {
            if !self.stage.is_gone(CLOSES)? {
                return Err("the interface did not close".into());
            }
            self.choose_in_tray(choice)?;
            self.wait_for_ui()?;
            if choice == Choice::ChooseGames {
                self.press(&[A])?;
                self.expect_shown(&folder, false)?;
                self.press(&[A, B, B, B, DOWN, DOWN, A])?;
            }
        }
        for is_on in [true, false] {
            self.choose_in_tray(Choice::Startup)?;
            let is_there = |_: &Stage| Ok(startup::read(NAME).is_some() == is_on);
            if !self.stage.wait_until(SAVED, is_there)? {
                return Err("the start with Windows did not change".into());
            }
            self.stage.log(&format!("starts with Windows: {is_on}"))?;
        }
        // Over the menu of a game.
        self.press(&[A])?;
        self.expect_game()?;
        self.choose_in_tray(Choice::Settings)?;
        self.wait_for_ui()?;
        self.press(&[RB, DOWN, A, A])?;
        self.expect_shown(&folder, false)?;
        self.choose_in_tray(Choice::Quit)?;
        if !self.stage.is_over(CLOSES)? || !self.stage.is_gone(CLOSES)? {
            return Err("the launcher did not end".into());
        }
        self.stage.log("the launcher ended")
    }

    /// Sends what Windows sends when the user chooses this in the menu.
    fn choose_in_tray(&mut self, choice: Choice) -> Outcome<()> {
        self.stage.log(&format!("the tray: {choice:?}"))?;
        tray::choose(choice)?;
        sleep(ANSWER);
        Ok(())
    }

    fn move_mouse(&mut self) -> Outcome<()> {
        let place = system::pointer().ok_or("there is no pointer")?;
        let ((width, height), _) = size_on_screen(foreground());
        let go = |x| unsafe { SetCursorPos(width / 2 + x, height / 2) };
        go(0)?;
        // It does not count right after the interface comes.
        sleep(Duration::from_millis(2500));
        go(-200)?;
        self.expect_front(true, "it stays for whoever opened it with the mouse")?;
        self.press(&[LB])?;
        sleep(Duration::from_secs(1));
        go(-190)?;
        self.expect_front(true, "a bump does nothing")?;
        // As Steam does with a stick.
        fs::write(&self.pad, format!("{LB:04x}"))?;
        sleep(PRESS);
        go(210)?;
        self.expect_front(true, "the controller does not count")?;
        fs::write(&self.pad, "0000")?;
        sleep(Duration::from_secs(1));
        go(410)?;
        self.expect_front(false, "the mouse minimizes it")?;
        self.press(&[A])?;
        self.expect_front(true, "a button brings it back")?;
        sleep(Duration::from_secs(2));
        go(0)?;
        self.expect_front(false, "the mouse minimizes it again")?;
        // As a click on the taskbar does.
        let window = self.window()?;
        restore(window);
        bring_to_front(window, &[], &[], Asked::ByUser);
        self.expect_front(true, "a click brings it back")?;
        sleep(Duration::from_millis(1500));
        go(300)?;
        self.expect_front(true, "it stays after that")?;
        unsafe { SetCursorPos(place.0, place.1)? };
        Ok(())
    }

    fn close_window(&mut self) -> Outcome<()> {
        let window = self.window()?;
        unsafe { PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0))? };
        if !self.stage.is_gone(CLOSES)? {
            return Err("the interface did not close".into());
        }
        sleep(Duration::from_secs(2));
        if self.stage.ui()?.is_some() {
            return Err("it opened again by itself".into());
        }
        self.press(&[GUIDE])?;
        self.wait_for_ui()
    }

    fn choose_picture(&mut self) -> Outcome<()> {
        let screens = displays::active()?;
        let [screen] = &screens[..] else {
            return Err("this proof needs a single display".into());
        };
        let can = &screen.display.can;
        let rates = can.rates((can.own.width, can.own.height));
        // How often to go to the right from the automatic one.
        let step = rates.iter().position(|hz| *hz != can.own.hz);
        let step = step.ok_or("the display has a single rate")?;
        let (own, new) = (
            can.own,
            Mode {
                hz: rates[step],
                ..can.own
            },
        );
        let choose = [vec![RIGHT; step + 1], vec![A]].concat();
        // The list, the display and its second row.
        self.press(&[MENU, A, A, DOWN])?;
        self.press(&choose)?;
        self.expect_mode(new, "the new picture is there", SAVED)?;
        sleep(Duration::from_secs(6));
        self.expect_mode(new, "it waits for an answer", SAVED)?;
        self.expect_mode(own, "it went back by itself", Duration::from_secs(8))?;
        let is_as_before = |settings: &Settings| {
            let mut known = settings.displays.iter();
            known.all(|it| it.picture == Picture::default())
        };
        self.expect("nothing was saved", is_as_before)?;
        self.press(&choose)?;
        self.expect_mode(new, "the new picture is there again", SAVED)?;
        // The question comes with it.
        sleep(2 * ANSWER);
        self.press(&[DOWN, A])?;
        self.expect("it was saved", move |settings| {
            settings
                .displays
                .iter()
                .any(|it| it.picture.hz == Some(new.hz))
        })?;
        sleep(Duration::from_secs(11));
        self.expect_mode(new, "it stays", SAVED)?;
        // Out of the settings, and Exit in the end of the menu.
        self.press(&[B, B, B, B, DOWN, DOWN, A])?;
        self.expect_mode(own, "Windows has its own again", SAVED)?;
        self.press(&[GUIDE])?;
        self.wait_for_ui()?;
        self.expect_mode(new, "it is back with the launcher", SAVED)?;
        crate::signals::send(crate::signals::Signal::Quit);
        self.expect_mode(own, "and gone with it", CLOSES)
    }

    fn expect_mode(&mut self, mode: Mode, what: &str, time: Duration) -> Outcome<()> {
        let is_there = |_: &Stage| Ok(displays::active()?.iter().any(|it| it.mode() == Some(mode)));
        if !self.stage.wait_until(time, is_there)? {
            return Err(format!("not so: {what}").into());
        }
        self.stage.log(what)
    }

    fn window(&self) -> Outcome<HWND> {
        let ui = self.stage.ui()?.ok_or("there is no interface")?;
        Ok(main_window(&[ui]).ok_or("the interface has no window")?)
    }

    /// Whether the interface is in front, once it had time to leave or to come.
    fn expect_front(&mut self, is_there: bool, what: &str) -> Outcome<()> {
        sleep(Duration::from_secs(1));
        if is_ui_in_front(&self.stage)? != is_there {
            return Err(format!("not so: {what}").into());
        }
        self.stage.log(what)
    }

    fn wait_for_ui(&mut self) -> Outcome<()> {
        self.stage.wait_for_ui()?;
        // Time to list the games and to draw.
        sleep(Duration::from_secs(1));
        Ok(())
    }

    fn open_choose(&mut self) -> Outcome<()> {
        // Its category is the second one, and it is the second row there.
        self.press(&[MENU, RB, DOWN, A])
    }

    fn press(&self, buttons: &[u16]) -> Outcome<()> {
        for button in buttons {
            hold(&self.pad, *button, PRESS)?;
            let is_move = [DOWN, RIGHT].contains(button);
            sleep(if is_move { PRESS } else { ANSWER });
        }
        Ok(())
    }

    /// Waits until the saved settings are as they should.
    fn expect(&mut self, what: &str, is_right: impl Fn(&Settings) -> bool) -> Outcome<()> {
        let settings = &self.settings;
        let is_saved = |_: &Stage| Ok(is_right(&settings.read()));
        if !self.stage.wait_until(SAVED, is_saved)? {
            return Err(format!("not saved: {what}").into());
        }
        self.stage.log(what)
    }

    fn expect_shown(&mut self, id: &str, is_shown: bool) -> Outcome<()> {
        self.expect(&format!("{id} is shown: {is_shown}"), |settings| {
            settings.chosen.get(id) == Some(&is_shown)
        })
    }

    fn expect_game(&mut self) -> Outcome<()> {
        if !self
            .stage
            .wait_until(GAME_OPENS, |stage| stage.is_game_in_front())?
        {
            return Err("the game is not in front".into());
        }
        self.stage.log("the game is in front")
    }

    /// Puts a fake game in a new folder.
    fn make_game(&self, folder: &Path) -> Outcome<()> {
        fs::create_dir_all(folder)?;
        for name in [FILE_NAME, "args.txt"] {
            fs::copy(self.folder_game.join(name), folder.join(name))?;
        }
        Ok(())
    }

    fn close_games(&self) {
        for pid in pids_in_folder(&self.stage.game).unwrap_or_default() {
            // It may have closed by itself meanwhile.
            let _ = trip::end(pid);
        }
    }
}

impl Drop for Proof {
    fn drop(&mut self) {
        self.close_games();
    }
}

/// A letter of a drive that leads to a folder, until this goes out of scope. The folder of the
/// proof is inside a hidden one, where Add game does not go.
struct Drive {
    letter: String,
    folder: HSTRING,
}

impl Drive {
    fn new(folder: &Path) -> Outcome<Self> {
        let used = unsafe { GetLogicalDrives() };
        let free = ('D'..='Z').rev().find(|letter| {
            let bit = *letter as u32 - 'A' as u32;
            used & (1 << bit) == 0
        });
        let letter = format!("{}:", free.ok_or("no letter is free")?);
        let folder = HSTRING::from(folder);
        let name = HSTRING::from(&letter);
        unsafe { DefineDosDeviceW(DEFINE_DOS_DEVICE_FLAGS(0), &name, &folder)? };
        Ok(Self { letter, folder })
    }

    fn path(&self) -> PathBuf {
        PathBuf::from(format!(r"{}\", self.letter))
    }
}

impl Drop for Drive {
    fn drop(&mut self) {
        let flags = DDD_REMOVE_DEFINITION | DDD_EXACT_MATCH_ON_REMOVE;
        let _ = unsafe { DefineDosDeviceW(flags, &HSTRING::from(&self.letter), &self.folder) };
    }
}
