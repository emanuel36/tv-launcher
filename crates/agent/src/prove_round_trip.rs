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

use windows::Win32::Foundation::{CloseHandle, HWND};
use windows::Win32::System::Threading::{OpenProcess, PROCESS_TERMINATE, TerminateProcess};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput,
    VIRTUAL_KEY, VK_ESCAPE, VK_RETURN,
};
use windows::Win32::UI::WindowsAndMessaging::{SW_MINIMIZE, ShowWindowAsync};

use crate::foreground::{foreground, main_window, process_of, size_on_screen};
use crate::processes::{pids_in_folder, real_path};
use crate::prove_return::FILE_NAME;

/// Where the game of the fake Steam is, from its folder.
pub const STEAM_GAME: &str = r"steamapps\common\Fake Steam Game";
const FOLDER_GAME: &str = "Fake Folder Game";

const NO_WINDOW: u32 = 0x0800_0000;
const POLL: Duration = Duration::from_millis(20);
/// Limits of each step.
const START: Duration = Duration::from_secs(15);
const GAME_IN_FRONT: Duration = Duration::from_secs(10);
const GAME_CLOSES: Duration = Duration::from_secs(20);
const BACK: Duration = Duration::from_secs(7);
const BACK_AFTER_CRASH: Duration = Duration::from_secs(10);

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
}

impl Case {
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "steam" => Some(Self::Steam),
            "folder" => Some(Self::Folder),
            "slow" => Some(Self::Slow),
            "minimized" => Some(Self::Minimized),
            "crash" => Some(Self::Crash),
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
struct Stage {
    case: Case,
    agent: Child,
    programs: PathBuf,
    game: PathBuf,
    data: PathBuf,
    start: Instant,
    log: File,
}

impl Stage {
    fn open(case: Case, log: &Path) -> Outcome<Self> {
        let own = std::env::current_exe()?;
        let build = own.parent().ok_or("no build folder")?;
        let root = build.join("proof-trip");
        if root.exists() {
            fs::remove_dir_all(&root)?;
        }
        let (programs, steam) = (root.join("bin"), root.join("steam"));
        let (games, data) = (root.join("games"), root.join("data"));
        let folder_game = games.join(FOLDER_GAME);
        for folder in [&programs, &data, &folder_game, &steam.join(STEAM_GAME)] {
            fs::create_dir_all(folder)?;
        }
        for name in ["tv-agent.exe", "tv-ui.exe"] {
            fs::copy(build.join(name), programs.join(name))?;
        }
        let fake = build.join("examples").join("fake_window.exe");
        fs::copy(&fake, steam.join("steam.exe"))?;
        let args = match case {
            Case::Slow => "--game --small 3 --seconds 4",
            Case::Steam | Case::Folder | Case::Minimized | Case::Crash => "--game --seconds 4",
        };
        for game in [&folder_game, &steam.join(STEAM_GAME)] {
            fs::copy(&fake, game.join(FILE_NAME))?;
            fs::write(game.join("args.txt"), args)?;
        }
        fs::write(
            steam.join(r"steamapps\appmanifest_10.acf"),
            "\"AppState\" { \"appid\" \"10\" \"name\" \"Fake Steam Game\" \"StateFlags\" \"4\" \
             \"installdir\" \"Fake Steam Game\" }",
        )?;

        let mut command = Command::new(programs.join("tv-agent.exe"));
        command.arg("--data").arg(&data);
        command.arg("--steam").arg(&steam);
        command.arg("--games").arg(&games);
        if case != Case::Folder {
            command.args(["--only", "steam-10"]);
        }
        let game = if case == Case::Folder {
            // Only this one is left, whatever the drive is.
            fs::remove_file(steam.join(r"steamapps\appmanifest_10.acf"))?;
            folder_game
        } else {
            steam.join(STEAM_GAME)
        };
        let agent = command.arg("--offline").creation_flags(NO_WINDOW).spawn()?;
        Ok(Self {
            case,
            agent,
            programs: real_path(&programs),
            game: real_path(&game),
            data,
            start: Instant::now(),
            log: File::create(log)?,
        })
    }

    fn log(&mut self, text: &str) -> Outcome<()> {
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
            self.press(VK_RETURN, ui)?;
            let pressed = Instant::now();
            if self.case == Case::Slow {
                sleep(Duration::from_millis(300));
                self.press(VK_ESCAPE, ui)?;
            }
            let reached = self.wait_until(GAME_IN_FRONT, |stage| stage.is_game_in_front())?;
            let opening = pressed.elapsed().as_millis();
            if reached {
                sleep(Duration::from_secs(1));
                match self.case {
                    Case::Minimized => minimize(main_window(&[ui]).ok_or("no interface")?),
                    Case::Crash => end(ui)?,
                    Case::Steam | Case::Folder | Case::Slow => {}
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

    /// The time played that the agent saved.
    fn played(&self) -> String {
        fs::read_to_string(self.data.join("played.json")).unwrap_or_default()
    }

    /// The process of the interface, which is the only other one in the folder of the agent.
    fn ui(&self) -> Outcome<Option<u32>> {
        let pids = pids_in_folder(&self.programs)?;
        Ok(pids.into_iter().find(|pid| *pid != self.agent.id()))
    }

    fn wait_for_ui(&mut self) -> Outcome<u32> {
        let in_front = |stage: &Self| Ok(stage.ui()? == Some(process_of(foreground())));
        if !self.wait_until(START, in_front)? {
            return Err("the interface is not in front".into());
        }
        Ok(self.ui()?.ok_or("the interface closed")?)
    }

    fn game_pids(&self) -> Outcome<Vec<u32>> {
        Ok(pids_in_folder(&self.game)?)
    }

    /// Whether the large window of the game is in front.
    fn is_game_in_front(&self) -> Outcome<bool> {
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

    fn wait_until(
        &mut self,
        limit: Duration,
        done: impl Fn(&Self) -> Outcome<bool>,
    ) -> Outcome<bool> {
        let start = Instant::now();
        while start.elapsed() < limit {
            if done(self)? {
                return Ok(true);
            }
            if self.agent.try_wait()?.is_some() {
                return Err("the agent closed".into());
            }
            sleep(POLL);
        }
        Ok(false)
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

fn minimize(window: HWND) {
    let _ = unsafe { ShowWindowAsync(window, SW_MINIMIZE) };
}

/// Ends the interface that this proof opened, as if it had crashed.
fn end(pid: u32) -> Outcome<()> {
    unsafe {
        let process = OpenProcess(PROCESS_TERMINATE, false, pid)?;
        let ended = TerminateProcess(process, 1);
        CloseHandle(process)?;
        ended?;
    }
    Ok(())
}
