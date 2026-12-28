//! Proves on this PC that the launcher can come back to the front (check D2). It uses fake windows,
//! from `examples/fake_window.rs`, and the same code that a real game will use.

use std::error::Error;
use std::fs::File;
use std::io::Write;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

use tv_core::game_watch::{GameWatch, WatchEvent};
use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_MOUSE, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEINPUT, SendInput,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, GetWindowRect, PostMessageW, SetCursorPos, WM_CLOSE, WindowFromPoint,
};

use crate::foreground::{Asked, bring_to_front, foreground, main_window, process_of};
use crate::processes::pids_in_folder;

/// Name of each copy of the fake window.
pub const FILE_NAME: &str = "fake.exe";

const NO_WINDOW: u32 = 0x0800_0000;
const GRACE: Duration = Duration::from_secs(1);
const POLL: Duration = Duration::from_millis(50);
const STEP_LIMIT: Duration = Duration::from_secs(15);

type Outcome<T> = Result<T, Box<dyn Error>>;

/// What happens to the game before the launcher comes back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Case {
    /// The game closes by itself, after restarting once.
    GameEnd,
    /// The game closes and another program is between it and the launcher.
    GameEndCovered,
    /// The game stays open.
    GameRunning,
}

impl Case {
    /// How long the fake game stays open, in seconds. A running one is closed by the proof.
    fn game_seconds(self) -> &'static str {
        if self == Self::GameRunning { "30" } else { "2" }
    }

    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "game-end" => Some(Self::GameEnd),
            "game-end-covered" => Some(Self::GameEndCovered),
            "game-running" => Some(Self::GameRunning),
            _ => None,
        }
    }
}

/// Waits for a line with the processes of the game, then brings the window back and prints the
/// method that worked. Each run of the proof starts it before the click, in a process of its own:
/// Windows trusts a process that is new, or that succeeded before, more than a resident one.
pub fn bring_back(window: isize) -> Outcome<()> {
    let mut line = String::new();
    std::io::stdin().read_line(&mut line)?;
    let game_pids: Result<Vec<u32>, _> = line.split_whitespace().map(str::parse).collect();
    println!(
        "{:?}",
        bring_to_front(HWND(window as *mut _), &game_pids?, &[], Asked::ByItself).method
    );
    Ok(())
}

/// Runs the proof and writes one line for each run, ending with `RESULT <ok>/<valid>`.
pub fn run(case: Case, runs: u32, log: &Path) -> Outcome<()> {
    let mut stage = Stage::open(case, log)?;
    let outcome = stage.play(runs);
    if let Err(error) = &outcome {
        stage.log(&format!("ERROR {error}"))?;
    }
    outcome
}

/// The fake windows, closed when this goes out of scope.
struct Stage {
    case: Case,
    launcher: Child,
    games: PathBuf,
    start: Instant,
    log: File,
}

impl Stage {
    fn open(case: Case, log: &Path) -> Outcome<Self> {
        let own = std::env::current_exe()?;
        let build = own.parent().ok_or("no build folder")?;
        let root = build.join("proof");
        for folder in ["launcher", "game", "cover"] {
            std::fs::create_dir_all(root.join(folder))?;
            let source = build.join("examples").join("fake_window.exe");
            std::fs::copy(source, root.join(folder).join(FILE_NAME))?;
        }
        let mut command = Command::new(root.join("launcher").join(FILE_NAME));
        command
            .args(["--launcher", "--game-seconds", case.game_seconds()])
            .creation_flags(NO_WINDOW);
        match case {
            Case::GameEnd => command.arg("--respawn"),
            Case::GameEndCovered => command.arg("--cover"),
            Case::GameRunning => &mut command,
        };
        Ok(Self {
            case,
            log: File::create(log)?,
            launcher: command.spawn()?,
            games: root.join("game"),
            start: Instant::now(),
        })
    }

    fn log(&mut self, text: &str) -> Outcome<()> {
        writeln!(
            self.log,
            "{:8.3} {text}",
            self.start.elapsed().as_secs_f32()
        )?;
        Ok(())
    }

    fn play(&mut self, runs: u32) -> Outcome<()> {
        let mut watch = GameWatch::new(GRACE);
        let (mut valid, mut ok) = (0, 0);
        self.log(&format!("CASE {:?}", self.case))?;
        for run in 1..=runs {
            let resident = self.start_resident()?;
            self.click_launcher()?;
            self.wait_for(&mut watch, WatchEvent::Started, STEP_LIMIT)?;
            let reached = self.wait_for_game_in_front()?;
            let attempt = if self.case == Case::GameRunning {
                sleep(Duration::from_secs(2));
                self.come_back(resident, &pids_in_folder(&self.games)?)?
            } else {
                self.wait_for(&mut watch, WatchEvent::Ended, STEP_LIMIT)?;
                self.come_back(resident, &[])?
            };
            if self.case == Case::GameRunning {
                self.close_games()?;
                self.wait_for(&mut watch, WatchEvent::Ended, STEP_LIMIT)?;
            }
            let verdict = match (
                reached,
                attempt.method.starts_with("Some") && attempt.stayed,
            ) {
                (false, _) => "INVALID",
                (true, true) => "OK",
                (true, false) => "FAILED",
            };
            valid += u32::from(reached);
            ok += u32::from(verdict == "OK");
            self.log(&format!(
                "RUN {run} {verdict} method={} already={} ms={} stayed={} before={}",
                attempt.method, attempt.already, attempt.ms, attempt.stayed, attempt.before
            ))?;
        }
        self.log(&format!("RESULT {ok}/{valid}"))
    }

    /// Starts the process that will bring the launcher back, as the agent would already be there.
    fn start_resident(&self) -> Outcome<Child> {
        let start = Instant::now();
        while self.window().is_err() && start.elapsed() < STEP_LIMIT {
            sleep(POLL);
        }
        let resident = Command::new(std::env::current_exe()?)
            .args(["bring-back", &(self.window()?.0 as isize).to_string()])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .creation_flags(NO_WINDOW)
            .spawn()?;
        // Time to be running before the click.
        sleep(Duration::from_millis(300));
        Ok(resident)
    }

    /// Clicks the launcher, as the user would, so that Windows lets it open a game in front.
    /// Nothing is clicked if another window is at that place.
    fn click_launcher(&self) -> Outcome<()> {
        let start = Instant::now();
        while start.elapsed() < STEP_LIMIT {
            sleep(POLL);
            let Ok(window) = self.window() else { continue };
            let mut area = RECT::default();
            let mut before = POINT::default();
            unsafe {
                GetWindowRect(window, &mut area)?;
                GetCursorPos(&mut before)?;
            }
            let center = POINT {
                x: (area.left + area.right) / 2,
                y: (area.top + area.bottom) / 2,
            };
            if unsafe { WindowFromPoint(center) } != window {
                continue;
            }
            unsafe { SetCursorPos(center.x, center.y)? };
            // Windows may trust whoever sends input, so the agent must not be the one that does.
            Command::new(std::env::current_exe()?)
                .arg("left-click")
                .creation_flags(NO_WINDOW)
                .status()?;
            // The click is delivered where the pointer is, so it only goes back afterwards.
            sleep(Duration::from_millis(200));
            unsafe { SetCursorPos(before.x, before.y)? };
            return Ok(());
        }
        Err("the launcher could not be clicked".into())
    }

    fn window(&self) -> Outcome<HWND> {
        Ok(main_window(&[self.launcher.id()]).ok_or("the launcher window was closed")?)
    }

    /// Tries to bring the launcher back, then waits for a second to see whether it stays.
    fn come_back(&self, mut resident: Child, game_pids: &[u32]) -> Outcome<Attempt> {
        let target = self.window()?;
        let front = foreground();
        let start = Instant::now();
        let pids: Vec<String> = game_pids.iter().map(u32::to_string).collect();
        writeln!(
            resident.stdin.take().ok_or("no input")?,
            "{}",
            pids.join(" ")
        )?;
        let output = resident.wait_with_output()?;
        let method = String::from_utf8(output.stdout)?.trim().to_owned();
        let ms = start.elapsed().as_millis();
        sleep(Duration::from_secs(1));
        Ok(Attempt {
            method,
            already: front == target,
            ms,
            stayed: foreground() == target,
            before: self.name_of(front)?,
        })
    }

    fn name_of(&self, window: HWND) -> Outcome<&'static str> {
        let pid = process_of(window);
        let cover = self.games.with_file_name("cover");
        Ok(if pid == 0 {
            "nothing"
        } else if pid == self.launcher.id() {
            "launcher"
        } else if pids_in_folder(&self.games)?.contains(&pid) {
            "game"
        } else if pids_in_folder(&cover)?.contains(&pid) {
            "cover"
        } else {
            "other"
        })
    }

    fn wait_for(
        &mut self,
        watch: &mut GameWatch,
        event: WatchEvent,
        limit: Duration,
    ) -> Outcome<()> {
        let start = Instant::now();
        while start.elapsed() < limit {
            let alive = !pids_in_folder(&self.games)?.is_empty();
            if let Some(seen) = watch.update(self.start.elapsed(), alive) {
                self.log(&format!("GAME {seen:?}"))?;
                if seen == event {
                    return Ok(());
                }
            }
            if self.launcher.try_wait()?.is_some() {
                return Err("the launcher was closed".into());
            }
            sleep(POLL);
        }
        Err(format!("no {event:?} in {} s", limit.as_secs()).into())
    }

    fn wait_for_game_in_front(&self) -> Outcome<bool> {
        let start = Instant::now();
        while start.elapsed() < Duration::from_millis(1500) {
            if pids_in_folder(&self.games)?.contains(&process_of(foreground())) {
                return Ok(true);
            }
            sleep(POLL);
        }
        Ok(false)
    }

    fn close_games(&self) -> Outcome<()> {
        if let Some(window) = main_window(&pids_in_folder(&self.games)?) {
            unsafe { PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0))? };
        }
        Ok(())
    }
}

impl Drop for Stage {
    fn drop(&mut self) {
        // The launcher closes the other program by itself, and games close on their own.
        if let Ok(window) = self.window() {
            let _ = unsafe { PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0)) };
            sleep(Duration::from_secs(1));
        }
        if matches!(self.launcher.try_wait(), Ok(None)) {
            let _ = self.launcher.kill();
        }
    }
}

/// Clicks where the pointer is. The proof calls it in a process of its own.
pub fn left_click() {
    let event = |flags| INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dwFlags: flags,
                ..Default::default()
            },
        },
    };
    let events = [event(MOUSEEVENTF_LEFTDOWN), event(MOUSEEVENTF_LEFTUP)];
    unsafe { SendInput(&events, size_of::<INPUT>() as i32) };
}

struct Attempt {
    method: String,
    already: bool,
    ms: u128,
    /// Whether the launcher was still in front a second later, before the game was closed.
    stayed: bool,
    before: &'static str,
}
