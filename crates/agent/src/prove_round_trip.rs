//! Proves on this PC the whole trip (checks D1, D2 and D3): a key opens a game, and the launcher
//! is back when it closes. The agent and the interface are the real ones, and only the games and
//! Steam are fake, from `examples/fake_window.rs`.

use std::error::Error;
use std::fs::{self, File};
use std::io::Write;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::thread::sleep;
use std::time::{Duration, Instant};

use tv_core::settings::Settings;
use tv_core::steam;
use windows::Win32::Foundation::{CloseHandle, LPARAM, WPARAM};
use windows::Win32::System::Threading::{OpenProcess, PROCESS_TERMINATE, TerminateProcess};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput,
    VIRTUAL_KEY, VK_DOWN, VK_ESCAPE, VK_RETURN,
};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_CLOSE};

use crate::files;
use crate::folder_games;
use crate::foreground::{foreground, main_window, minimize, process_of, size_on_screen};
use crate::launcher::SETTINGS;
use crate::processes::{pids_in_folder, program_name, real_path};
use crate::prove_return::FILE_NAME;
use crate::system;

/// Where the game of the fake Steam is, from its folder.
pub const STEAM_GAME: &str = r"steamapps\common\Fake Steam Game";
const FOLDER_GAME: &str = "Fake Folder Game";
/// The folder of the program that covers a game.
pub const COVER: &str = "cover";
/// While this file is next to the fake Steam, it asks something instead of opening the game, once.
pub const QUESTION: &str = "question.txt";
/// What it says if the window does not get the front.
pub const BEHIND: &str = "--behind";

const NO_WINDOW: u32 = 0x0800_0000;
const POLL: Duration = Duration::from_millis(20);
/// Limits of each step.
const START: Duration = Duration::from_secs(15);
const GAME_IN_FRONT: Duration = Duration::from_secs(10);
const GAME_CLOSES: Duration = Duration::from_secs(20);
const BACK: Duration = Duration::from_secs(7);
/// The message shows 60 s after the key.
const MESSAGE: Duration = Duration::from_secs(63);
const BACK_AFTER_CRASH: Duration = Duration::from_secs(10);
/// The same for a real game, which is left alone for a while. The limit to reach the front leaves
/// time to see the message that the launcher shows after 60 s.
const REAL_IN_FRONT: Duration = Duration::from_secs(75);
const REAL_PLAY: Duration = Duration::from_secs(30);
const LOOK: Duration = Duration::from_millis(200);

type Outcome<T> = Result<T, Box<dyn Error>>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Case {
    /// A game of Steam.
    Steam,
    /// A game without a store.
    Folder,
    /// The user leaves the opening screen, and the game has a small window first.
    Slow,
    /// The interface is minimized during the game.
    Minimized,
    /// The interface is ended during the game.
    Crash,
    /// Steam asks something instead of opening the game, and the user tries again from the message.
    Timeout,
    /// The same, with the window of Steam behind the launcher.
    Behind,
    /// The game is minimized, and the user goes back to it.
    Resume,
}

impl Case {
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "steam" => Some(Self::Steam),
            "folder" => Some(Self::Folder),
            "slow" => Some(Self::Slow),
            "minimized" => Some(Self::Minimized),
            "crash" => Some(Self::Crash),
            "timeout" => Some(Self::Timeout),
            "behind" => Some(Self::Behind),
            "resume" => Some(Self::Resume),
            _ => None,
        }
    }
}

/// Runs the proof and writes one line for each run, ending with `RESULT <ok>/<runs>`.
pub fn run(case: Case, runs: u32, log: &Path) -> Outcome<()> {
    let mut stage = Stage::open(case, log)?;
    let outcome = stage.play(runs);
    if let Err(error) = &outcome {
        stage.log(&format!("ERROR {error}"))?;
    }
    outcome
}

/// Opens a real game of Steam, given as `steam-<id>`, leaves it alone for a while and closes it.
/// Without progress to lose, it is ended if it does not close when asked.
pub fn run_real(id: &str, log: &Path) -> Outcome<()> {
    let (mut stage, _) = Stage::open_real(id, log, false)?;
    let outcome = stage.play_real();
    if let Err(error) = &outcome {
        stage.log(&format!("ERROR {error}"))?;
    }
    outcome
}

/// Presses a key if this process is in front. The proof calls it in a process of its own, as
/// Windows may trust whoever sends input.
pub fn press_key(key: u16, pid: u32) {
    if process_of(foreground()) != pid {
        return;
    }
    let event = |flags: KEYBD_EVENT_FLAGS| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(key),
                dwFlags: flags,
                ..Default::default()
            },
        },
    };
    let events = [event(KEYBD_EVENT_FLAGS(0)), event(KEYEVENTF_KEYUP)];
    unsafe { SendInput(&events, size_of::<INPUT>() as i32) };
}

/// The agent, with its folders. It is ended when this goes out of scope.
pub(crate) struct Stage {
    case: Case,
    agent: Child,
    programs: PathBuf,
    pub game: PathBuf,
    data: PathBuf,
    start: Instant,
    log: File,
}

impl Stage {
    fn open(case: Case, log: &Path) -> Outcome<Self> {
        let args = match case {
            Case::Slow => "--game --small 3 --seconds 4",
            Case::Resume => "--game --seconds 8",
            _ => "--game --seconds 4",
        };
        let (root, [steam_game, folder_game], mut command) = fakes(args)?;
        if case != Case::Folder {
            command.args(["--only", "steam-10"]);
        }
        let game = if case == Case::Folder {
            // Only this one is left, whatever the drive is.
            fs::remove_file(root.join(r"steam\steamapps\appmanifest_10.acf"))?;
            folder_game
        } else {
            steam_game
        };
        Self::start(case, &mut command, &root, &game, log)
    }

    /// The same with a game of this PC. Returns also the file of the controller, which the agent
    /// only reads if `with_pad`.
    pub fn open_real(id: &str, log: &Path, with_pad: bool) -> Outcome<(Self, PathBuf)> {
        let mut games = system::steam_folder().map_or(Vec::new(), |it| steam::installed(&it));
        let others = folder_games::installed(&folder_games::roots());
        games.extend(others.into_iter().map(|found| found.game));
        let game = games.iter().find(|game| game.id == id);
        let game = game.ok_or("this game is not installed")?;
        if !pids_in_folder(&real_path(&game.folder))?.is_empty() {
            return Err("the game is already open".into());
        }
        let (_, root) = new_folder()?;
        set_up(&root, [id.to_owned()])?;
        let mut command = agent(&root);
        command.args(["--only", id]);
        let pad = root.join("pad.txt");
        if with_pad {
            fs::write(&pad, "0000")?;
            command.arg("--pad").arg(&pad);
        }
        let stage = Self::start(Case::Steam, &mut command, &root, &game.folder, log)?;
        Ok((stage, pad))
    }

    pub fn start(
        case: Case,
        command: &mut Command,
        root: &Path,
        game: &Path,
        log: &Path,
    ) -> Outcome<Self> {
        Ok(Self {
            case,
            agent: command.creation_flags(NO_WINDOW).spawn()?,
            programs: real_path(&root.join("bin")),
            game: real_path(game),
            data: root.join("data"),
            start: Instant::now(),
            log: File::create(log)?,
        })
    }

    /// Ends the agent as if it had crashed.
    pub fn end_agent(&mut self) -> Outcome<()> {
        self.log("the agent crashes")?;
        self.agent.kill()?;
        self.agent.wait()?;
        Ok(())
    }

    pub fn start_again(&mut self, command: &mut Command) -> Outcome<()> {
        self.log("the agent starts")?;
        self.agent = command.spawn()?;
        Ok(())
    }

    /// Whether the agent ends by itself.
    pub fn is_over(&mut self, limit: Duration) -> Outcome<bool> {
        let start = Instant::now();
        while self.agent.try_wait()?.is_none() {
            if start.elapsed() > limit {
                return Ok(false);
            }
            sleep(POLL);
        }
        Ok(true)
    }

    /// Whether the interface closes, after the agent did.
    pub fn is_gone(&self, limit: Duration) -> Outcome<bool> {
        let start = Instant::now();
        while self.ui()?.is_some() {
            if start.elapsed() > limit {
                return Ok(false);
            }
            sleep(POLL);
        }
        Ok(true)
    }

    pub fn log(&mut self, text: &str) -> Outcome<()> {
        let now = self.start.elapsed().as_secs_f32();
        writeln!(self.log, "{now:8.3} {text}")?;
        Ok(())
    }

    fn play(&mut self, runs: u32) -> Outcome<()> {
        self.log(&format!("CASE {:?}", self.case))?;
        let mut ok = 0;
        for run in 1..=runs {
            let ui = self.wait_for_ui()?;
            // Time to list the games and to draw.
            sleep(Duration::from_secs(1));
            let before = self.played();
            let is_asked = matches!(self.case, Case::Timeout | Case::Behind);
            if is_asked {
                let how = if self.case == Case::Behind {
                    BEHIND
                } else {
                    ""
                };
                fs::write(self.programs.with_file_name("steam").join(QUESTION), how)?;
            }
            self.press(VK_RETURN, ui)?;
            let pressed = Instant::now();
            if self.case == Case::Slow {
                sleep(Duration::from_millis(300));
                self.press(VK_ESCAPE, ui)?;
            }
            if is_asked {
                self.try_again(ui)?;
            }
            let mut reached = self.wait_until(GAME_IN_FRONT, |stage| stage.is_game_in_front())?;
            let opening = pressed.elapsed().as_millis();
            if reached {
                sleep(Duration::from_secs(1));
                match self.case {
                    Case::Minimized => minimize(main_window(&[ui]).ok_or("no interface")?),
                    Case::Crash => end(ui)?,
                    Case::Resume => reached = self.resume(ui)?,
                    Case::Steam | Case::Folder | Case::Slow | Case::Timeout | Case::Behind => {}
                }
            }
            if !self.wait_until(GAME_CLOSES, |stage| Ok(stage.game_pids()?.is_empty()))? {
                return Err("the game did not close".into());
            }
            let closed = Instant::now();
            let limit = if self.case == Case::Crash {
                BACK_AFTER_CRASH
            } else {
                BACK
            };
            let is_back = |stage: &Self| Ok(stage.ui()? == Some(process_of(foreground())));
            let back = self.wait_until(limit, is_back)?;
            let returning = closed.elapsed().as_millis();
            // The agent waits before it says that the game ended, and must not disturb then.
            let saved = self.wait_until(limit, |stage| Ok(stage.played() != before))?;
            sleep(Duration::from_secs(1));
            let stayed = is_back(self)?;
            let played = self.played();
            let is_ok = reached && back && stayed && saved;
            ok += u32::from(is_ok);
            self.log(&format!(
                "RUN {run} {} game_in_front={reached} ms={opening} back={back} ms={returning} \
                 stayed={stayed} saved={saved} played={played}",
                if is_ok { "OK" } else { "FAILED" }
            ))?;
        }
        self.log(&format!("RESULT {ok}/{runs}"))
    }

    /// Waits for the message over the window of Steam, and chooses to try again.
    fn try_again(&mut self, ui: u32) -> Outcome<()> {
        let is_front = |ui| process_of(foreground()) == ui;
        let count = |stage: &Self| stage.agent_log().matches("the game did not appear").count();
        let before = count(self);
        // Windows does not always give it the front, and the message has to come in any case.
        let is_steam_first = self.wait_until(GAME_IN_FRONT, |_| Ok(!is_front(ui)))?;
        self.log(&format!(
            "the window of Steam is in front: {is_steam_first}"
        ))?;
        if is_steam_first && self.case == Case::Behind {
            return Err("the window of Steam did not stay behind".into());
        }
        if !self.wait_until(MESSAGE, |stage| Ok(count(stage) > before && is_front(ui)))? {
            return Err("the message did not come to the front".into());
        }
        self.log("the message is in front")?;
        sleep(Duration::from_millis(500));
        self.press(VK_DOWN, ui)?;
        self.press(VK_RETURN, ui)
    }

    /// Minimizes the game, as many do when they lose the front, and goes back to it.
    fn resume(&mut self, ui: u32) -> Outcome<bool> {
        minimize(foreground());
        if !self.wait_until(BACK, |_| Ok(process_of(foreground()) == ui))? {
            return Err("the interface is not behind the game".into());
        }
        sleep(Duration::from_millis(500));
        self.press(VK_RETURN, ui)?;
        self.wait_until(BACK, |stage| stage.is_game_in_front())
    }

    /// Opens the real game, leaves it alone and closes it.
    fn play_real(&mut self) -> Outcome<()> {
        let ui = self.wait_for_ui()?;
        // Time to list the game and to prepare its art.
        sleep(Duration::from_secs(8));
        self.press(VK_RETURN, ui)?;
        let pressed = Instant::now();
        self.log("the key was pressed")?;
        let reached = self.follow(REAL_IN_FRONT, |stage| stage.is_game_in_front())?;
        let opening = pressed.elapsed().as_secs_f32();
        self.log(&format!("game in front: {reached} after {opening:.1} s"))?;
        if reached {
            self.follow(REAL_PLAY, |_| Ok(false))?;
        }

        let pids = self.game_pids()?;
        if let Some(window) = main_window(&pids) {
            self.log("asked to close")?;
            unsafe { PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0))? };
        }
        let is_closed = |stage: &Self| Ok(stage.game_pids()?.is_empty());
        if !self.follow(GAME_CLOSES, is_closed)? {
            // It was never played, so there is no progress to lose.
            self.log("still open, so its processes are ended")?;
            for pid in self.game_pids()? {
                end(pid)?;
            }
            self.follow(GAME_CLOSES, is_closed)?;
        }
        let closed = Instant::now();
        let before = self.played();
        let is_back = |stage: &Self| Ok(stage.ui()? == Some(process_of(foreground())));
        let back = self.follow(BACK_AFTER_CRASH, is_back)?;
        let returning = closed.elapsed().as_secs_f32();
        let saved = self.follow(BACK_AFTER_CRASH, |stage| Ok(stage.played() != before))?;
        sleep(Duration::from_secs(1));
        let stayed = is_back(self)?;
        let is_ok = reached && back && stayed && saved;
        self.log(&format!(
            "RESULT {} back={back} after {returning:.1} s stayed={stayed} saved={saved} played={}",
            if is_ok { "OK" } else { "FAILED" },
            self.played()
        ))
    }

    /// Waits as `wait_until`, and writes what changes in the windows of the game and in front.
    /// Only names of programs and sizes, as titles may have personal data.
    pub fn follow(
        &mut self,
        limit: Duration,
        done: impl Fn(&Self) -> Outcome<bool>,
    ) -> Outcome<bool> {
        let start = Instant::now();
        let mut last = String::new();
        while start.elapsed() < limit {
            let pids = self.game_pids()?;
            let mut names: Vec<_> = pids.iter().filter_map(|pid| program_name(*pid)).collect();
            names.sort();
            let window = main_window(&pids).map(|window| size_on_screen(window).0);
            let front = program_name(process_of(foreground()));
            let now = format!("game={names:?} window={window:?} front={front:?}");
            if now != last {
                self.log(&now)?;
                last = now;
            }
            if self.wait_until(LOOK, &done)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// The time played that the agent saved.
    pub fn played(&self) -> String {
        fs::read_to_string(self.data.join("played.json")).unwrap_or_default()
    }

    /// What the agent wrote until now.
    pub fn agent_log(&self) -> String {
        fs::read_to_string(self.data.join("agent.log")).unwrap_or_default()
    }

    /// The processes of the program that covers the game.
    pub fn cover_pids(&self) -> Outcome<Vec<u32>> {
        Ok(pids_in_folder(&self.programs.with_file_name(COVER))?)
    }

    /// The process of the interface, which is the only other one in the folder of the agent.
    pub fn ui(&self) -> Outcome<Option<u32>> {
        let pids = pids_in_folder(&self.programs)?;
        Ok(pids.into_iter().find(|pid| *pid != self.agent.id()))
    }

    pub fn wait_for_ui(&mut self) -> Outcome<u32> {
        let in_front = |stage: &Self| Ok(stage.ui()? == Some(process_of(foreground())));
        if !self.wait_until(START, in_front)? {
            return Err("the interface is not in front".into());
        }
        Ok(self.ui()?.ok_or("the interface closed")?)
    }

    pub fn game_pids(&self) -> Outcome<Vec<u32>> {
        Ok(pids_in_folder(&self.game)?)
    }

    /// Whether the large window of the game is in front.
    pub fn is_game_in_front(&self) -> Outcome<bool> {
        let front = foreground();
        let (size, screen) = size_on_screen(front);
        Ok(size == screen && self.game_pids()?.contains(&process_of(front)))
    }

    fn press(&self, key: VIRTUAL_KEY, ui: u32) -> Outcome<()> {
        Command::new(std::env::current_exe()?)
            .args(["press-key", &key.0.to_string(), &ui.to_string()])
            .creation_flags(NO_WINDOW)
            .status()?;
        Ok(())
    }

    pub fn wait_until(
        &mut self,
        limit: Duration,
        done: impl Fn(&Self) -> Outcome<bool>,
    ) -> Outcome<bool> {
        let start = Instant::now();
        // Looks at least once, however short the limit is.
        loop {
            if done(self)? {
                return Ok(true);
            }
            if self.agent.try_wait()?.is_some() {
                return Err("the agent closed".into());
            }
            if start.elapsed() >= limit {
                return Ok(false);
            }
            sleep(POLL);
        }
    }
}

impl Drop for Stage {
    fn drop(&mut self) {
        // The interface closes when the agent does, and the games close on their own.
        let _ = self.agent.kill();
        let _ = self.agent.wait();
        // The next proof replaces its program.
        let start = Instant::now();
        while start.elapsed() < START && !matches!(self.ui(), Ok(None)) {
            sleep(POLL);
        }
    }
}

/// Prepares a fake Steam with a game, a game without a store and the program that covers them.
/// Returns the folder of the proof, those of both games and the agent, ready to start.
pub(crate) fn fakes(game_args: &str) -> Outcome<(PathBuf, [PathBuf; 2], Command)> {
    let (build, root) = new_folder()?;
    let (steam, games) = (root.join("steam"), root.join("games"));
    let both = [steam.join(STEAM_GAME), games.join(FOLDER_GAME)];
    let fake = build.join("examples").join("fake_window.exe");
    for folder in both.iter().chain([&root.join(COVER)]) {
        fs::create_dir_all(folder)?;
        fs::copy(&fake, folder.join(FILE_NAME))?;
    }
    fs::copy(&fake, steam.join("steam.exe"))?;
    for game in &both {
        fs::write(game.join("args.txt"), game_args)?;
    }
    fs::write(
        steam.join(r"steamapps\appmanifest_10.acf"),
        "\"AppState\" { \"appid\" \"10\" \"name\" \"Fake Steam Game\" \"StateFlags\" \"4\" \
         \"installdir\" \"Fake Steam Game\" }",
    )?;
    let found = folder_games::installed(std::slice::from_ref(&games));
    set_up(&root, found.into_iter().map(|found| found.game.id))?;
    let programs = root.join("programs");
    fs::create_dir_all(&programs)?;
    let mut command = agent(&root);
    command.arg("--steam").arg(&steam);
    command.arg("--programs").arg(&programs);
    command.arg("--games").arg(&games).arg("--offline");
    Ok((root, both.map(|game| real_path(&game)), command))
}

/// Writes the settings of someone who already chose these games.
fn set_up(root: &Path, ids: impl IntoIterator<Item = String>) -> Outcome<()> {
    let settings = Settings {
        is_set_up: true,
        chosen: ids.into_iter().map(|id| (id, true)).collect(),
        ..Settings::default()
    };
    files::save(&root.join("data").join(SETTINGS), &settings)?;
    Ok(())
}

/// Creates the folder of the proof, with copies of both programs, and returns the folder where they
/// were built and the new one.
fn new_folder() -> Outcome<(PathBuf, PathBuf)> {
    let own = std::env::current_exe()?;
    let build = own.parent().ok_or("no build folder")?;
    let root = build.join("proof-trip");
    if root.exists() {
        fs::remove_dir_all(&root)?;
    }
    fs::create_dir_all(root.join("bin"))?;
    fs::create_dir_all(root.join("data"))?;
    for name in ["tv-agent.exe", "tv-ui.exe"] {
        fs::copy(build.join(name), root.join("bin").join(name))?;
    }
    Ok((build.to_owned(), root))
}

/// The copy of the agent in that folder, still without the options about games.
fn agent(root: &Path) -> Command {
    let mut command = Command::new(root.join("bin").join("tv-agent.exe"));
    command.arg("--data").arg(root.join("data"));
    command
}

/// Ends a process that a proof opened, as if it had crashed.
pub(crate) fn end(pid: u32) -> Outcome<()> {
    unsafe {
        let process = OpenProcess(PROCESS_TERMINATE, false, pid)?;
        let ended = TerminateProcess(process, 1);
        CloseHandle(process)?;
        ended?;
    }
    Ok(())
}
