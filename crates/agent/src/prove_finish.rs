//! Proves on this PC the parts that change it for good, without doing so: what would put it to
//! sleep goes to a file, and the registry and the Start menu get a name of the proof (checks F1 to
//! F5).

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::thread::sleep;
use std::time::{Duration, Instant};

use tv_core::gesture::{GUIDE, MENU};
use tv_core::rows::Row;
use tv_core::settings::Settings;

use crate::files;
use crate::install::{self, Places};
use crate::processes::{pids_in_folder, real_path};
use crate::prove_during_game::{hold, is_ui_in_front};
use crate::prove_round_trip::{self as trip, Stage};
use crate::settings_file::SettingsFile;
use crate::startup::{self, PROGRAM, Startup};
use crate::system;

const NAME: &str = "TV Launcher proof";

const A: u16 = 0x1000;
const B: u16 = 0x2000;
const DOWN: u16 = 0x0002;
const RIGHT: u16 = 0x0008;

const SECOND: Duration = Duration::from_secs(1);
const PRESS: Duration = Duration::from_millis(80);
const ANSWER: Duration = Duration::from_millis(300);
const OPENS: Duration = Duration::from_secs(10);
/// How many times a program is ended while it saves.
const ENDS: u32 = 50;

type Outcome<T> = Result<T, Box<dyn Error>>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Case {
    /// The menu asks for sleep and shut down, also with a game open.
    Power,
    /// The row of the settings turns the start with Windows on and off.
    Startup,
    /// Installs, installs again over the running one, and uninstalls from the installed copy.
    Install,
    /// A program is ended many times while it saves the settings.
    Saves,
}

impl Case {
    pub fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "power" => Self::Power,
            "startup" => Self::Startup,
            "install" => Self::Install,
            "saves" => Self::Saves,
            _ => return None,
        })
    }
}

/// Runs the proof and writes one line for each run, ending with `RESULT <ok>/<runs>`.
pub fn run(case: Case, runs: u32, log: &Path) -> Outcome<()> {
    if system::is_running() {
        return Err("the launcher is running".into());
    }
    let mut lines = vec![format!("CASE {case:?}")];
    let mut ok = 0;
    for run in 1..=runs {
        let log = log.with_extension(format!("{run}.txt"));
        let outcome = match case {
            Case::Power => with_launcher(&log, prove_power),
            Case::Startup => with_launcher(&log, prove_startup),
            Case::Install => prove_install(),
            Case::Saves => prove_saves(),
        };
        lines.push(match outcome {
            Ok(()) => format!("RUN {run} OK"),
            Err(error) => format!("RUN {run} FAILED {error}"),
        });
        ok += u32::from(lines.last().is_some_and(|line| line.ends_with("OK")));
    }
    lines.push(format!("RESULT {ok}/{runs}"));
    Ok(fs::write(log, lines.join("\n"))?)
}

struct Proof {
    stage: Stage,
    root: PathBuf,
    pad: PathBuf,
    /// Where the launcher writes what it would do to the PC.
    power: PathBuf,
}

/// Runs a part of the proof with the launcher and fake games.
fn with_launcher(log: &Path, prove: fn(&mut Proof) -> Outcome<()>) -> Outcome<()> {
    let (root, [_, game], mut command) = trip::fakes("--game --seconds 300")?;
    let (pad, power) = (root.join("pad.txt"), root.join("power.txt"));
    fs::write(&pad, "0000")?;
    command.arg("--pad").arg(&pad).arg("--power").arg(&power);
    command.args(["--name", NAME]);
    let stage = Stage::start(trip::Case::Folder, &mut command, &root, &game, log)?;
    let mut proof = Proof {
        stage,
        root,
        pad,
        power,
    };
    proof.stage.wait_for_ui()?;
    // Time to list the games and to draw.
    sleep(SECOND);
    let outcome = prove(&mut proof);
    for pid in pids_in_folder(&proof.stage.game).unwrap_or_default() {
        // It may have closed by itself meanwhile.
        let _ = trip::end(pid);
    }
    outcome
}

impl Proof {
    fn press(&self, buttons: &[u16]) -> Outcome<()> {
        for button in buttons {
            hold(&self.pad, *button, PRESS)?;
            sleep(ANSWER);
        }
        Ok(())
    }

    /// Waits until the launcher does this to the PC, and forgets it.
    fn expect(&mut self, what: &str) -> Outcome<()> {
        let is_done = |power: &Path| fs::read_to_string(power).is_ok_and(|it| it == what);
        let power = self.power.clone();
        if !self.stage.wait_until(3 * SECOND, |_| Ok(is_done(&power)))? {
            return Err(format!("not done: {what}").into());
        }
        fs::remove_file(power)?;
        self.stage.log(&format!("done: {what}"))
    }

    fn expect_nothing(&mut self, when: &str) -> Outcome<()> {
        match self.power.exists() {
            true => Err(format!("done {when}").into()),
            false => self.stage.log(&format!("nothing done {when}")),
        }
    }
}

fn prove_power(proof: &mut Proof) -> Outcome<()> {
    proof.press(&[B])?;
    hold(&proof.pad, A, 2 * SECOND)?;
    proof.expect_nothing("with the button down")?;
    sleep(SECOND / 2);
    proof.expect_nothing("half a second later")?;
    proof.expect("Sleep")?;
    proof.press(&[B, DOWN, A])?;
    proof.expect("ShutDown")?;

    proof.press(&[A])?;
    let opened = proof
        .stage
        .wait_until(OPENS, |stage| stage.is_game_in_front())?;
    if !opened {
        return Err("the game did not open".into());
    }
    sleep(2 * SECOND);
    proof.press(&[GUIDE])?;
    if !proof.stage.wait_until(5 * SECOND, is_ui_in_front)? {
        return Err("the launcher did not come".into());
    }
    sleep(SECOND);
    // Out of the menu of the game, and into the one of the launcher. Cancel is first.
    proof.press(&[B, B, A, A])?;
    sleep(2 * SECOND);
    proof.expect_nothing("after Cancel")?;
    proof.press(&[A, DOWN, A])?;
    proof.expect("Sleep")?;
    match proof.stage.game_pids()?.is_empty() {
        true => Err("the game closed".into()),
        false => Ok(()),
    }
}

/// Removes the entry of the proof, whatever happens to it.
struct Entry(Startup);

impl Drop for Entry {
    fn drop(&mut self) {
        let _ = self.0.set(false);
    }
}

fn prove_startup(proof: &mut Proof) -> Outcome<()> {
    let program = proof.root.join("bin").join(PROGRAM);
    let entry = Entry(Startup::new(NAME, &program));
    if startup::read(NAME).is_some() {
        return Err("the entry of the proof is there already".into());
    }
    let place = Row::ALL.iter().position(|row| *row == Row::Startup);
    proof.press(&[MENU])?;
    proof.press(&vec![DOWN; place.ok_or("no row")?])?;
    for is_on in [true, false, true] {
        proof.press(&[RIGHT])?;
        let is_right = |_: &Stage| Ok(entry.0.is_on() == is_on);
        if !proof.stage.wait_until(2 * SECOND, is_right)? {
            return Err(format!("the start with Windows is not {is_on}").into());
        }
        let command = startup::read(NAME);
        proof
            .stage
            .log(&format!("on: {is_on}, {}", command.is_some()))?;
    }
    Ok(())
}

fn prove_install() -> Outcome<()> {
    let places = Places::of_user(NAME)?;
    if places.programs.exists() {
        return Err("the folder of the proof is there already".into());
    }
    let outcome = install_and_remove(&places);
    if outcome.is_err() {
        let _ = install::stop();
        let _ = install::uninstall(&places);
    }
    outcome
}

fn install_and_remove(places: &Places) -> Outcome<()> {
    let own = std::env::current_exe()?;
    let build = own.parent().ok_or("no build folder")?;
    let (root, _, fakes) = trip::fakes("--game --seconds 4")?;
    let run = |program: PathBuf, what: &str| -> Outcome<()> {
        let mut command = Command::new(program);
        command.arg(what).args(fakes.get_args());
        command.args(["--background", "--name", NAME]);
        match command.status()?.success() {
            true => Ok(()),
            false => Err(format!("{what} failed").into()),
        }
    };
    let entry = Startup::new(NAME, &places.program());
    let shortcut = places.menu.join(format!("{NAME}.lnk"));
    let folder = real_path(places.programs.parent().ok_or("no folder")?).join(NAME);
    let running = || -> Outcome<Vec<u32>> { Ok(pids_in_folder(&folder)?) };

    run(build.join(PROGRAM), "--install")?;
    wait_until("it runs", || {
        Ok(running()?.len() == 1 && system::is_running())
    })?;
    let first = running()?;
    expect("it starts with Windows", entry.is_on())?;
    expect("the shortcut is there", shortcut.is_file())?;

    // One without the interface next to it changes nothing.
    let half = root.join("half");
    fs::create_dir_all(&half)?;
    fs::copy(build.join(PROGRAM), half.join(PROGRAM))?;
    expect(
        "half of it fails",
        run(half.join(PROGRAM), "--install").is_err(),
    )?;
    expect(
        "the same one runs",
        running()? == first && system::is_running(),
    )?;

    // The user turned it off, and an update keeps that.
    entry.set(false)?;
    run(build.join(PROGRAM), "--install")?;
    let is_new = || Ok(running()?.len() == 1 && running()? != first && system::is_running());
    wait_until("the new one runs", is_new)?;
    expect("the choice stays", !entry.is_on())?;
    let count = fs::read_dir(&places.programs)?.count();
    expect("only both programs are there", count == 2)?;

    entry.set(true)?;
    run(places.program(), "--uninstall")?;
    wait_until("the folder is gone", || Ok(!places.programs.exists()))?;
    expect("nothing runs", !system::is_running())?;
    expect("the shortcut is gone", !shortcut.exists())?;
    expect("nothing starts with Windows", startup::read(NAME).is_none())?;
    expect("the data stays", root.join("data").is_dir())
}

fn expect(what: &str, is_right: bool) -> Outcome<()> {
    match is_right {
        true => Ok(()),
        false => Err(format!("not true: {what}").into()),
    }
}

fn wait_until(what: &str, is_right: impl Fn() -> Outcome<bool>) -> Outcome<()> {
    let start = Instant::now();
    while !is_right()? {
        expect(what, start.elapsed() < OPENS)?;
        sleep(ANSWER);
    }
    Ok(())
}

/// Changes a file of settings until this program is ended.
pub fn save_forever(file: &Path) -> Outcome<()> {
    let file = SettingsFile::new(file.to_owned());
    for number in 0.. {
        file.change(|settings| fill(settings, number))?;
    }
    Ok(())
}

/// Many games, so that saving takes a while, all with the same number.
fn fill(settings: &mut Settings, number: u32) {
    settings.delay_seconds = number;
    let games = (0..500).map(|game| (format!("game-{game}"), number.is_multiple_of(2)));
    settings.chosen = games.collect();
}

fn prove_saves() -> Outcome<()> {
    /// Ends the program when it goes out of scope.
    struct Saver(Child);
    impl Drop for Saver {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    let file = std::env::temp_dir().join(format!("tv-saves-{}.json", std::process::id()));
    let own = std::env::current_exe()?;
    let mut last = 0;
    for end in 0..ENDS {
        let saver = Command::new(&own).arg("save-forever").arg(&file).spawn()?;
        let saver = Saver(saver);
        // Always in another moment of saving.
        sleep(Duration::from_millis(60 + u64::from(end % 17)));
        drop(saver);
        let settings: Settings = files::read(&file)?;
        let mut whole = settings.clone();
        fill(&mut whole, settings.delay_seconds);
        expect("the settings are whole", settings == whole)?;
        last = settings.delay_seconds.max(last);
    }
    // The next one can still save, and nothing is left behind.
    SettingsFile::new(file.clone()).change(|settings| settings.delay_seconds = 5)?;
    fs::remove_file(&file)?;
    expect("it saved many times", last > 1)
}
