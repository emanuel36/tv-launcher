//! Proves on this PC what happens when a TV connects and leaves (checks C1 to C9). The monitor
//! plays the TV: a file connects and disconnects it, and another rate shows the change of mode. The
//! games and the controller are fake, as in the other proofs.

use std::error::Error;
use std::ffi::c_void;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicU32, Ordering};
use std::thread::sleep;
use std::time::{Duration, Instant};

use tv_core::displays::Mode;
use tv_core::gesture::GUIDE;
use tv_core::settings::{Known, Settings};
use windows::Win32::Foundation::{HANDLE, HLOCAL, LPARAM, LocalFree, WPARAM};
use windows::Win32::System::Power::{
    DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS, POWERBROADCAST_SETTING, PowerGetActiveScheme,
    PowerReadACValueIndex, PowerSetActiveScheme, PowerSettingRegisterNotification,
    PowerWriteACValueIndex,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_MOUSE, MOUSE_EVENT_FLAGS, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP,
    MOUSEEVENTF_MOVE, MOUSEINPUT, SendInput,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DEVICE_NOTIFY_CALLBACK, FindWindowW, PBT_APMRESUMEAUTOMATIC, PostMessageW, SendMessageW,
    SetCursorPos, WM_ENDSESSION, WM_POWERBROADCAST, WM_QUERYENDSESSION,
};
use windows::core::{GUID, w};

use crate::displays::{self, Screen};
use crate::files;
use crate::foreground::{foreground, main_window, minimize, size_on_screen};
use crate::launcher::SETTINGS;
use crate::processes::pids_in_folder;
use crate::prove_during_game::{ANSWER_YES, hold, is_ui_in_front};
use crate::prove_round_trip::{self as trip, Stage};
use crate::signals::{self, Signal};
use crate::sound::Sound;
use crate::system;

/// The mode of the TV, and the one that the fake game chooses.
const TV_HZ: u32 = 60;
const GAME_HZ: u32 = 120;

const A: u16 = 0x1000;
const B: u16 = 0x2000;
const DOWN: u16 = 0x0002;
const RIGHT: u16 = 0x0008;
const LEFT: u16 = 0x0004;

const SECOND: Duration = Duration::from_secs(1);
const PRESS: Duration = Duration::from_millis(80);
/// A display connects after 5 s of being there, and Windows may take a while to change it.
const CONNECTS: Duration = Duration::from_secs(12);
/// The launcher waits 5 s to be sure that a game ended.
const BACK: Duration = Duration::from_secs(8);
const UNDONE: Duration = Duration::from_secs(5);
const SCREEN_OFF: Duration = Duration::from_secs(60);

type Outcome<T> = Result<T, Box<dyn Error>>;
type Steps = Vec<(&'static str, bool)>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Case {
    /// The display does not have the automatic start.
    Off,
    Connect,
    /// The user chooses Exit while the display is there.
    Exit,
    /// The display is gone for 5 s.
    Blink,
    /// The same, with the interface minimized before.
    Behind,
    Leave,
    /// The display leaves and comes back during a game.
    Game,
    /// The game changes the mode.
    GameMode,
    /// The display connects during a game.
    GameFirst,
    /// The agent is ended twice, and starts again without the display.
    Crash,
    Mouse,
    /// The controller keeps the screen on.
    Awake,
    /// Windows ends with a game open.
    End,
    /// Another program does not let Windows end.
    Kept,
    /// The PC wakes up with another mode.
    Wake,
}

impl Case {
    pub fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "off" => Self::Off,
            "connect" => Self::Connect,
            "exit" => Self::Exit,
            "blink" => Self::Blink,
            "behind" => Self::Behind,
            "leave" => Self::Leave,
            "game" => Self::Game,
            "game-mode" => Self::GameMode,
            "game-first" => Self::GameFirst,
            "crash" => Self::Crash,
            "mouse" => Self::Mouse,
            "awake" => Self::Awake,
            "end" => Self::End,
            "kept" => Self::Kept,
            "wake" => Self::Wake,
            _ => return None,
        })
    }
}

/// Runs the proof and writes one line for each run, ending with `RESULT <ok>/<runs>`. Each run has
/// a log of its own next to it.
pub fn run(case: Case, runs: u32, log: &Path) -> Outcome<()> {
    let own = State::now()?;
    let outcome = move_sound_away().and_then(|()| run_all(case, runs, log));
    own.put_back()?;
    outcome
}

/// The session moves the sound to the display, so it has to be somewhere else before.
fn move_sound_away() -> Outcome<()> {
    let sound = Sound::new()?;
    let of_screen = the_screen()?.container().and_then(|it| sound.output_of(it));
    if let Some(output) = of_screen.filter(|it| sound.default_output().as_ref() == Some(it)) {
        let other = sound
            .another(&output)
            .ok_or("there is no other sound output")?;
        sound.set_default(&other)?;
    }
    Ok(())
}

fn run_all(case: Case, runs: u32, log: &Path) -> Outcome<()> {
    let before = State::now()?;
    let mut lines = vec![format!("CASE {case:?} from {} Hz", before.mode.hz)];
    let mut ok = 0;
    for run in 1..=runs {
        let outcome = run_once(case, &log.with_extension(format!("{run}.txt")), &before);
        // Whatever happened, the PC is left as it was.
        let is_left = before.put_back()?;
        lines.push(match outcome {
            Ok(failed) if failed.is_empty() && is_left => {
                ok += 1;
                format!("RUN {run} OK")
            }
            Ok(failed) => format!("RUN {run} FAILED {failed:?}, undone by itself: {is_left}"),
            Err(error) => format!("RUN {run} ERROR {error}, undone by itself: {is_left}"),
        });
    }
    lines.push(format!("RESULT {ok}/{runs}"));
    Ok(fs::write(log, lines.join("\n"))?)
}

/// Returns the steps that failed.
fn run_once(case: Case, log: &Path, before: &State) -> Outcome<Vec<&'static str>> {
    let tv = the_screen()?;
    let mode = Mode {
        hz: TV_HZ,
        ..before.mode
    };
    let args = match case {
        Case::GameMode => {
            let (width, height) = (mode.width, mode.height);
            format!("--game --seconds 6 --mode {width}x{height}@{GAME_HZ}")
        }
        _ => "--game --seconds 300".into(),
    };
    let (root, games, mut command) = trip::fakes(&args)?;
    let (pad, plug) = (root.join("pad.txt"), root.join("display.txt"));
    fs::write(&pad, "0000")?;
    fs::write(&plug, "0")?;
    let settings = Settings {
        displays: vec![Known {
            id: tv.display.id.clone(),
            name: tv.display.name.clone(),
            auto: case != Case::Off,
            ..Known::default()
        }],
        is_set_up: true,
        ..Settings::default()
    };
    files::save(&root.join("data").join(SETTINGS), &settings)?;
    command.args(["--only", "steam-10", "--background"]);
    command.arg("--pad").arg(&pad).arg("--display").arg(&plug);
    let Mode { width, height, hz } = mode;
    command.arg("--mode").arg(format!("{width}x{height}@{hz}"));
    let stage = Stage::start(trip::Case::Steam, &mut command, &root, &games[0], log)?;
    let sound = Sound::new()?;
    let container = tv.container().ok_or("the display has no container")?;
    let output = sound.output_of(container);
    let mut proof = Proof {
        stage,
        command,
        pad,
        plug,
        before,
        tv: State {
            mode,
            sound: output.ok_or("the display has no sound")?,
        },
    };
    if proof.before.sound == proof.tv.sound {
        return Err("the sound is already on the display".into());
    }
    let outcome = proof.play(case);
    if let Err(error) = &outcome {
        proof.stage.log(&format!("ERROR {error}"))?;
    }
    for pid in pids_in_folder(&proof.stage.game).unwrap_or_default() {
        // It may have closed by itself meanwhile.
        let _ = trip::end(pid);
    }
    let mut steps = outcome?;
    signals::send(Signal::Quit);
    steps.push(("the agent ends", proof.stage.is_over(BACK)?));
    steps.push(("everything is undone", State::now()? == *before));
    let mut failed = Vec::new();
    for (step, is_ok) in steps {
        proof.stage.log(&format!("  {step}: {is_ok}"))?;
        if !is_ok {
            failed.push(step);
        }
    }
    Ok(failed)
}

/// The only display, which plays the TV.
fn the_screen() -> Outcome<Screen> {
    let mut screens = displays::active()?;
    match (screens.pop(), screens.is_empty()) {
        (Some(screen), true) => Ok(screen),
        _ => Err("this proof needs a single display".into()),
    }
}

/// What a session changes.
#[derive(Clone, Debug, PartialEq)]
struct State {
    mode: Mode,
    sound: String,
}

impl State {
    fn now() -> Outcome<Self> {
        Ok(Self {
            mode: the_screen()?.mode().ok_or("the display has no mode")?,
            sound: Sound::new()?.default_output().ok_or("there is no sound")?,
        })
    }

    /// Returns whether everything already was like this.
    fn put_back(&self) -> Outcome<bool> {
        let now = Self::now()?;
        if now.mode != self.mode {
            displays::restore_modes()?;
        }
        if now.sound != self.sound {
            Sound::new()?.set_default(&self.sound)?;
        }
        Ok(now == *self)
    }
}

/// Sends to the launcher what Windows would.
fn tell(message: u32, first: usize) -> Outcome<isize> {
    let window = unsafe { FindWindowW(w!("TvLauncherDisplays"), None)? };
    let result = unsafe { SendMessageW(window, message, Some(WPARAM(first)), Some(LPARAM(0))) };
    Ok(result.0)
}

struct Proof<'a> {
    stage: Stage,
    command: Command,
    pad: PathBuf,
    /// Connects and disconnects the display.
    plug: PathBuf,
    before: &'a State,
    tv: State,
}

impl Proof<'_> {
    fn play(&mut self, case: Case) -> Outcome<Steps> {
        self.stage.log(&format!("CASE {case:?}"))?;
        // Time to see that there is no display, and which output has the sound.
        sleep(3 * SECOND);
        let mut steps = vec![("nothing opens before", self.stage.ui()?.is_none())];
        match case {
            Case::Off => {
                self.connect(true)?;
                let opened = |stage: &Stage| Ok(stage.ui()?.is_some());
                let opened = self.stage.wait_until(10 * SECOND, opened)?;
                steps.push(("nothing opens", !opened));
                steps.push(("nothing changes", State::now()? == *self.before));
            }
            Case::Connect => self.start(&mut steps)?,
            Case::Exit => {
                self.start(&mut steps)?;
                // The menu of the launcher, with Exit in the end.
                self.press(&[B, DOWN, DOWN, A])?;
                steps.push(("it closes", self.is_closed(3 * SECOND)?));
                steps.push(("undone in 5 s", self.is_state(self.before.clone(), UNDONE)?));
                let opens = |stage: &Stage| Ok(stage.ui()?.is_some());
                let opened = self.stage.wait_until(10 * SECOND, opens)?;
                steps.push(("it stays closed", !opened));
                self.connect(false)?;
                sleep(4 * SECOND);
                self.connect(true)?;
                let opened = self.stage.wait_until(10 * SECOND, opens)?;
                steps.push(("a blink does not open it", !opened));
                self.press(&[GUIDE])?;
                let came = self.stage.wait_until(5 * SECOND, is_ui_in_front)?;
                steps.push(("a tap opens it", came));
                steps.push(("a new session", self.is_state(self.tv.clone(), UNDONE)?));
            }
            Case::Blink => {
                self.start(&mut steps)?;
                let ui = self.stage.ui()?;
                self.connect(false)?;
                steps.push(("minimized in 2 s", self.is_hidden(2 * SECOND)?));
                sleep(3 * SECOND);
                steps.push(("nothing is undone", State::now()? == self.tv));
                self.connect(true)?;
                let came = self.stage.wait_until(4 * SECOND, is_ui_in_front)?;
                steps.push(("it comes back", came));
                steps.push(("the same one", ui.is_some() && self.stage.ui()? == ui));
                steps.push(("nothing changed", State::now()? == self.tv));
            }
            Case::Behind => {
                self.start(&mut steps)?;
                let ui = self.stage.ui()?.ok_or("no interface")?;
                minimize(main_window(&[ui]).ok_or("no window")?);
                sleep(SECOND);
                self.connect(false)?;
                sleep(4 * SECOND);
                self.connect(true)?;
                let came = self.stage.wait_until(5 * SECOND, is_ui_in_front)?;
                steps.push(("it stays behind", !came));
            }
            Case::Leave => {
                self.start(&mut steps)?;
                let start = Instant::now();
                self.connect(false)?;
                let closed = self.is_closed(15 * SECOND)?;
                let time = self.took("it closed", start)?;
                steps.push(("closed in 10 to 15 s", closed && time >= 10.0));
                steps.push(("undone", self.is_state(self.before.clone(), 2 * SECOND)?));
            }
            Case::Game => self.leave_during_game(&mut steps)?,
            Case::GameMode => {
                self.start(&mut steps)?;
                self.press(&[A])?;
                let of_game = Mode {
                    hz: GAME_HZ,
                    ..self.tv.mode
                };
                let is_changed = |_: &Stage| Ok(the_screen()?.mode() == Some(of_game));
                let changed = self.stage.wait_until(10 * SECOND, is_changed)?;
                steps.push(("the game changes the mode", changed));
                let ended = |stage: &Stage| Ok(stage.game_pids()?.is_empty());
                steps.push(("the game ends", self.stage.wait_until(10 * SECOND, ended)?));
                let came = self.stage.wait_until(BACK, is_ui_in_front)?;
                steps.push(("the launcher comes", came));
                // Only once the launcher is sure that the game ended.
                steps.push(("its mode is back", self.is_state(self.tv.clone(), BACK)?));
                steps.push(("it fills the screen", self.is_filling()?));
            }
            Case::GameFirst => self.connect_during_game(&mut steps)?,
            Case::Crash => self.crash(&mut steps)?,
            Case::Mouse => self.move_mouse(&mut steps)?,
            Case::Awake => self.stay_awake(&mut steps)?,
            Case::End => {
                self.start(&mut steps)?;
                steps.push(("the game opens", self.open_game()?));
                let before = self.stage.played();
                steps.push(("Windows may end", tell(WM_QUERYENDSESSION, 0)? == 1));
                let start = Instant::now();
                tell(WM_ENDSESSION, 1)?;
                let time = self.took("Windows was let go", start)?;
                steps.push(("in less than 4 s", time < 4.0));
                // By then, everything is done already.
                steps.push(("undone", State::now()? == *self.before));
                steps.push(("the time is saved", self.stage.played() != before));
                steps.push(("the launcher closes", self.stage.is_gone(SECOND)?));
                steps.push(("and the agent", self.stage.is_over(SECOND)?));
            }
            Case::Kept => {
                self.start(&mut steps)?;
                let ui = self.stage.ui()?.ok_or("no interface")?;
                tell(WM_QUERYENDSESSION, 0)?;
                sleep(SECOND);
                trip::end(ui)?;
                let opens = |stage: &Stage| Ok(stage.ui()?.is_some_and(|new| new != ui));
                let opened = self.stage.wait_until(5 * SECOND, opens)?;
                steps.push(("nothing opens meanwhile", !opened));
                tell(WM_ENDSESSION, 0)?;
                let opened = self.stage.wait_until(5 * SECOND, opens)?;
                steps.push(("then it opens", opened));
                sleep(2 * SECOND);
                steps.push(("nothing is undone", State::now()? == self.tv));
            }
            Case::Wake => {
                self.start(&mut steps)?;
                let other = Mode {
                    hz: GAME_HZ,
                    ..self.tv.mode
                };
                the_screen()?.set_mode(other)?;
                sleep(3 * SECOND);
                let is_other = the_screen()?.mode() == Some(other);
                steps.push(("another mode", is_other));
                tell(WM_POWERBROADCAST, PBT_APMRESUMEAUTOMATIC as usize)?;
                steps.push(("its mode is back", self.is_state(self.tv.clone(), UNDONE)?));
                let came = self.stage.wait_until(5 * SECOND, is_ui_in_front)?;
                steps.push(("it is in front", came));
                steps.push(("it fills the screen", self.is_filling()?));
            }
        }
        Ok(steps)
    }

    fn connect(&mut self, on: bool) -> Outcome<()> {
        fs::write(&self.plug, if on { "1" } else { "0" })?;
        self.stage.log(&format!("display connected: {on}"))
    }

    /// Connects the display and follows the start of the session.
    fn start(&mut self, steps: &mut Steps) -> Outcome<()> {
        let start = Instant::now();
        self.connect(true)?;
        let came = self.stage.wait_until(CONNECTS, is_ui_in_front)?;
        let time = self.took("it opened", start)?;
        steps.push(("opens in 5 to 12 s", came && time >= 5.0));
        steps.push(("mode and sound", self.is_state(self.tv.clone(), UNDONE)?));
        steps.push(("fills the screen", self.is_filling()?));
        // The launcher ignores the Xbox button just after a controller connects, and the mouse
        // after it opens.
        sleep(3 * SECOND);
        Ok(())
    }

    fn took(&mut self, what: &str, start: Instant) -> Outcome<f32> {
        let time = start.elapsed().as_secs_f32();
        self.stage.log(&format!("  {what} after {time:.1} s"))?;
        Ok(time)
    }

    fn press(&self, buttons: &[u16]) -> Outcome<()> {
        for button in buttons {
            hold(&self.pad, *button, PRESS)?;
            sleep(SECOND / 5);
        }
        Ok(())
    }

    fn is_state(&mut self, wanted: State, limit: Duration) -> Outcome<bool> {
        let start = Instant::now();
        let is_there = self
            .stage
            .wait_until(limit, |_| Ok(State::now()? == wanted))?;
        self.took("the changes", start)?;
        Ok(is_there)
    }

    fn is_closed(&mut self, limit: Duration) -> Outcome<bool> {
        self.stage
            .wait_until(limit, |stage| Ok(stage.ui()?.is_none()))
    }

    fn is_hidden(&mut self, limit: Duration) -> Outcome<bool> {
        self.stage
            .wait_until(limit, |stage| Ok(!is_ui_in_front(stage)?))
    }

    /// Whether the interface has the size of the screen, which takes a moment after a change.
    fn is_filling(&mut self) -> Outcome<bool> {
        self.stage.wait_until(2 * SECOND, |stage| {
            let window = stage.ui()?.and_then(|ui| main_window(&[ui]));
            Ok(window.is_some_and(|window| {
                let (size, screen) = size_on_screen(window);
                size == screen
            }))
        })
    }

    fn open_game(&mut self) -> Outcome<bool> {
        self.press(&[A])?;
        let opened = self
            .stage
            .wait_until(10 * SECOND, |stage| stage.is_game_in_front())?;
        // Some time to be noticed as a running game.
        sleep(2 * SECOND);
        Ok(opened && self.stage.is_game_in_front()?)
    }

    fn leave_during_game(&mut self, steps: &mut Steps) -> Outcome<()> {
        self.start(steps)?;
        steps.push(("the game opens", self.open_game()?));
        self.connect(false)?;
        steps.push(("the launcher closes", self.is_closed(15 * SECOND)?));
        steps.push(("undone", self.is_state(self.before.clone(), 2 * SECOND)?));
        steps.push(("the game stays", self.stage.is_game_in_front()?));
        self.connect(true)?;
        let only_sound = State {
            mode: self.before.mode,
            sound: self.tv.sound.clone(),
        };
        steps.push(("only the sound moves", self.is_state(only_sound, CONNECTS)?));
        sleep(SECOND);
        let is_alone = self.stage.ui()?.is_none() && self.stage.is_game_in_front()?;
        steps.push(("nothing over the game", is_alone));
        self.press(&[GUIDE])?;
        let came = self.stage.wait_until(5 * SECOND, is_ui_in_front)?;
        steps.push(("a tap brings the launcher", came));
        sleep(SECOND);
        // Only the menu of the game closes it with these.
        self.press(&[DOWN, A, DOWN, A])?;
        let ended = |stage: &Stage| Ok(stage.game_pids()?.is_empty());
        let ended = self.stage.wait_until(3 * SECOND, ended)?;
        steps.push(("its menu closes the game", ended));
        steps.push(("then the picture", self.is_state(self.tv.clone(), BACK)?));
        Ok(())
    }

    fn connect_during_game(&mut self, steps: &mut Steps) -> Outcome<()> {
        // Without the display, the launcher is called on the desk. The button does not count just
        // after a controller connects.
        sleep(3 * SECOND);
        self.press(&[GUIDE])?;
        let came = self.stage.wait_until(5 * SECOND, is_ui_in_front)?;
        steps.push(("a tap opens the launcher", came));
        sleep(2 * SECOND);
        steps.push(("nothing changes", State::now()? == *self.before));
        steps.push(("the game opens", self.open_game()?));
        self.connect(true)?;
        let only_sound = State {
            mode: self.before.mode,
            sound: self.tv.sound.clone(),
        };
        steps.push((
            "only the sound moves",
            self.is_state(only_sound.clone(), CONNECTS)?,
        ));
        sleep(2 * SECOND);
        let is_left = State::now()? == only_sound && self.stage.is_game_in_front()?;
        steps.push(("the game is left alone", is_left));
        let window = main_window(&self.stage.game_pids()?).ok_or("the game has no window")?;
        unsafe { PostMessageW(Some(window), ANSWER_YES, WPARAM(0), LPARAM(0))? };
        let came = self.stage.wait_until(BACK, is_ui_in_front)?;
        steps.push(("the launcher comes", came));
        steps.push(("then the picture", self.is_state(self.tv.clone(), BACK)?));
        steps.push(("it fills the screen", self.is_filling()?));
        Ok(())
    }

    fn crash(&mut self, steps: &mut Steps) -> Outcome<()> {
        self.start(steps)?;
        let only_sound = State {
            mode: self.before.mode,
            sound: self.tv.sound.clone(),
        };
        for name in ["the mode is back alone", "and again"] {
            self.stage.end_agent()?;
            let start = Instant::now();
            while State::now()? != only_sound && start.elapsed() < 2 * SECOND {
                sleep(SECOND / 20);
            }
            self.took("the mode", start)?;
            steps.push((name, State::now()? == only_sound));
            while self.stage.ui()?.is_some() && start.elapsed() < 3 * SECOND {
                sleep(SECOND / 20);
            }
            steps.push(("the interface closes", self.stage.ui()?.is_none()));
            if name == "and again" {
                break;
            }
            self.stage.start_again(&mut self.command)?;
            let came = self.stage.wait_until(CONNECTS, is_ui_in_front)?;
            steps.push(("it opens again", came));
            steps.push(("with the mode", self.is_state(self.tv.clone(), UNDONE)?));
            sleep(2 * SECOND);
        }
        self.connect(false)?;
        self.stage.start_again(&mut self.command)?;
        steps.push((
            "the sound is back",
            self.is_state(self.before.clone(), UNDONE)?,
        ));
        let opened = |stage: &Stage| Ok(stage.ui()?.is_some());
        let opened = self.stage.wait_until(7 * SECOND, opened)?;
        steps.push(("nothing opens", !opened));
        Ok(())
    }

    fn move_mouse(&mut self, steps: &mut Steps) -> Outcome<()> {
        let place = system::pointer().ok_or("there is no pointer")?;
        let ((width, height), _) = size_on_screen(foreground());
        let (x, y) = (width / 2, height / 2);
        let go = |x, y| unsafe { SetCursorPos(x, y) };
        go(x, y)?;
        self.start(steps)?;
        go(x + 10, y)?;
        steps.push(("a bump does nothing", !self.is_hidden(SECOND)?));
        go(x + 210, y)?;
        steps.push(("the mouse minimizes it", self.is_hidden(SECOND)?));
        sleep(SECOND);
        self.press(&[A])?;
        let came = self.stage.wait_until(2 * SECOND, is_ui_in_front)?;
        steps.push(("a button brings it back", came));
        sleep(3 * SECOND);
        let is_idle = self.stage.game_pids()?.is_empty() && is_ui_in_front(&self.stage)?;
        steps.push(("and opens nothing", is_idle));
        go(place.0, place.1)?;
        Ok(())
    }

    /// The screen stays on while the controller is used, and turns off without it.
    fn stay_awake(&mut self, steps: &mut Steps) -> Outcome<()> {
        self.start(steps)?;
        watch_screen()?;
        // Moving the mouse by nothing counts as someone being here, so both parts start equal.
        touch();
        let timeout = ScreenTimeout::set(SCREEN_OFF.as_secs() as u32)?;
        let start = Instant::now();
        let mut stayed = true;
        while start.elapsed() < SCREEN_OFF * 3 / 2 {
            self.press(&[RIGHT, LEFT])?;
            stayed &= SCREEN.load(Ordering::Relaxed) == ON;
            sleep(3 * SECOND);
        }
        self.took("the controller was left", start)?;
        steps.push(("on with the controller", stayed));
        let start = Instant::now();
        let is_off = |_: &Stage| Ok(SCREEN.load(Ordering::Relaxed) != ON);
        let is_off = self.stage.wait_until(SCREEN_OFF * 3 / 2, is_off)?;
        self.took("the screen turned off", start)?;
        steps.push(("off without it", is_off));
        drop(timeout);
        touch();
        let is_on = |_: &Stage| Ok(SCREEN.load(Ordering::Relaxed) == ON);
        self.stage.wait_until(10 * SECOND, is_on)?;
        // A display that was off may need a while to be there again.
        sleep(3 * SECOND);
        Ok(())
    }
}

/// `GUID_CONSOLE_DISPLAY_STATE`, `GUID_VIDEO_SUBGROUP` and `GUID_VIDEO_POWERDOWN_TIMEOUT`.
const SCREEN_STATE: GUID = GUID::from_u128(0x6fe69556_704a_47a0_8f24_c28d936fda47);
static VIDEO: GUID = GUID::from_u128(0x7516b95f_f776_4464_8c53_06167f40cc99);
static VIDEO_TIMEOUT: GUID = GUID::from_u128(0x3c0bc021_c8a8_4e07_a973_6b14cbcb2b7e);

/// What Windows last said about the screen: off, on or dimmed.
static SCREEN: AtomicU32 = AtomicU32::new(ON);
const ON: u32 = 1;

/// Follows whether the screen is on, until the program ends.
fn watch_screen() -> Outcome<()> {
    unsafe extern "system" fn hear(_: *const c_void, _: u32, setting: *const c_void) -> u32 {
        let setting = setting.cast::<POWERBROADCAST_SETTING>();
        // This one always has a number of 4 bytes.
        let state = unsafe { (&raw const (*setting).Data).cast::<u32>().read_unaligned() };
        SCREEN.store(state, Ordering::Relaxed);
        0
    }
    // Windows keeps using it.
    let listener = Box::leak(Box::new(DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS {
        Callback: Some(hear),
        Context: null_mut(),
    }));
    let recipient = HANDLE((listener as *mut DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS).cast());
    let mut handle = null_mut();
    let flags = DEVICE_NOTIFY_CALLBACK;
    unsafe { PowerSettingRegisterNotification(&SCREEN_STATE, flags, recipient, &mut handle) }
        .ok()?;
    Ok(())
}

/// Counts as someone using the PC, which also turns the screen on.
pub(crate) fn touch() {
    send([mouse(1, MOUSEEVENTF_MOVE), mouse(-1, MOUSEEVENTF_MOVE)]);
}

/// Clicks where the pointer is.
pub(crate) fn click() {
    send([mouse(0, MOUSEEVENTF_LEFTDOWN), mouse(0, MOUSEEVENTF_LEFTUP)]);
}

fn mouse(dx: i32, flags: MOUSE_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx,
                dwFlags: flags,
                ..Default::default()
            },
        },
    }
}

fn send(events: [INPUT; 2]) {
    unsafe { SendInput(&events, size_of::<INPUT>() as i32) };
}

/// Another time to turn the screen off, until it goes out of scope.
struct ScreenTimeout {
    plan: GUID,
    before: u32,
}

impl ScreenTimeout {
    fn set(seconds: u32) -> Outcome<Self> {
        let (plan, mut before) = (active_plan()?, 0);
        let (group, setting) = (Some(&raw const VIDEO), Some(&raw const VIDEO_TIMEOUT));
        unsafe { PowerReadACValueIndex(None, Some(&plan), group, setting, &mut before) }.ok()?;
        let timeout = Self { plan, before };
        timeout.write(seconds)?;
        Ok(timeout)
    }

    fn write(&self, seconds: u32) -> Outcome<()> {
        let (group, setting) = (Some(&raw const VIDEO), Some(&raw const VIDEO_TIMEOUT));
        unsafe {
            PowerWriteACValueIndex(None, &self.plan, group, setting, seconds).ok()?;
            PowerSetActiveScheme(None, Some(&self.plan)).ok()?;
        }
        Ok(())
    }
}

impl Drop for ScreenTimeout {
    fn drop(&mut self) {
        if let Err(error) = self.write(self.before) {
            let minutes = self.before / 60;
            eprintln!("set the screen to turn off after {minutes} minutes by hand: {error}");
        }
    }
}

fn active_plan() -> Outcome<GUID> {
    let mut plan = null_mut();
    unsafe {
        PowerGetActiveScheme(None, &mut plan).ok()?;
        let content = *plan;
        LocalFree(Some(HLOCAL(plan.cast())));
        Ok(content)
    }
}
