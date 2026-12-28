//! Fake launcher, game and program for the proof of coming back to the front. Never shipped.
//!
//! `tv-agent prove-return` copies it into three sibling folders, `launcher`, `game` and `cover`, so
//! that each one is found by its folder, as a real game is.
//!
//! `tv-agent prove-round-trip` uses it as the games and as Steam. Real games get no arguments, so
//! without them it reads `args.txt`, next to it.
//!
//! - `steam://rungameid/<id>`: acts as Steam, which takes a second to open the game, or to ask
//!   something in a window of its own if there is a `question.txt` next to it, which may say that
//!   Windows does not give the front to it (`--behind`). With a `window.txt`,
//!   it shows a window for 3 s first.
//! - `--game --small <n> --seconds <n>`: a small window first, then the game in another process.
//! - `--game --mode <width>x<height>@<hz>`: changes the mode of the display while it is open.
//! - `--game --confirm-close | --ignore-close | --hang`: what it does when asked to close.
//! - `--launcher --game-seconds <n> [--respawn] [--cover]`: opens a game on each click.
//! - `--game --seconds <n> [--respawn]`: closes by itself. With `--respawn`, a copy starts first.
//! - `--plain --game-seconds <n>`: stays open between the launcher and the game it opens.

use std::cell::{Cell, RefCell};
use std::fs::OpenOptions;
use std::io::Write as _;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command};
use std::thread::sleep;
use std::time::Duration;

use tv_agent::displays;
use tv_agent::prove_during_game::{
    ANSWER_NO, ANSWER_YES, FREEZE, HIDDEN, HIDE, KEYS, OPEN_FULL_SCREEN, OPEN_WINDOW,
    QUESTION_WIDTH, STEAM_WINDOW,
};
use tv_agent::prove_return::FILE_NAME;
use tv_agent::prove_round_trip::{BEHIND, COVER, QUESTION, STEAM_GAME};
use tv_core::displays::Mode;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateFontW, CreateSolidBrush, DEFAULT_CHARSET, DT_CENTER, DT_SINGLELINE,
    DT_VCENTER, DrawTextW, EndPaint, PAINTSTRUCT, SelectObject, SetBkMode, SetTextColor,
    TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::VK_ESCAPE;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

const NO_WINDOW: u32 = 0x0800_0000;
const CLOSE_TIMER: usize = 1;
const COPY_TIMER: usize = 2;
const GAME_TIMER: usize = 3;
const LARGE_TIMER: usize = 4;
const SHOW_TIMER: usize = 5;

/// What a game does when it is asked to close.
#[derive(Clone, Copy, PartialEq)]
enum OnClose {
    End,
    Ask,
    Ignore,
    Hang,
}

#[derive(Clone, Copy, PartialEq)]
enum Role {
    Launcher,
    Game,
    Plain,
}

struct State {
    role: Role,
    seconds: u32,
    respawn: bool,
    cover: bool,
    cover_process: RefCell<Option<Child>>,
    on_close: OnClose,
    /// Where the game asks something.
    question: Cell<Option<HWND>>,
    /// Opens the game of Steam when it closes.
    then_game: bool,
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

fn with_state<T>(action: impl FnOnce(&State) -> T) -> Option<T> {
    STATE.with_borrow(|state| state.as_ref().map(action))
}

fn main() -> windows::core::Result<()> {
    let mut args: Vec<String> = std::env::args().collect();
    if args.iter().any(|arg| arg.starts_with("steam://rungameid/")) {
        sleep(Duration::from_secs(1));
        let args_of_steam = if own_folder().join(STEAM_WINDOW).exists() {
            ["steam", "--question", "--seconds", "3", "--then-game"].as_slice()
        } else if let Ok(how) = std::fs::read_to_string(own_folder().join(QUESTION)) {
            let _ = std::fs::remove_file(own_folder().join(QUESTION));
            // Longer than the launcher waits before its message.
            match how == BEHIND {
                true => ["steam", "--question", "--seconds", "75", BEHIND].as_slice(),
                false => &["steam", "--question", "--seconds", "75"],
            }
        } else {
            open_steam_game();
            return Ok(());
        };
        args = args_of_steam.iter().map(|arg| (*arg).to_owned()).collect();
    }
    if args.len() == 1 {
        let saved = std::fs::read_to_string(own_folder().join("args.txt")).unwrap_or_default();
        args.extend(saved.split_whitespace().map(str::to_owned));
    }
    let has = |name: &str| args.iter().any(|arg| arg == name);
    let number = |name: &str| {
        let at = args.iter().position(|arg| arg == name)?;
        args.get(at + 1)?.parse().ok()
    };
    let (role, color) = if has("--game") {
        (Role::Game, 0x0020_1060)
    } else if has("--plain") || has("--question") {
        (Role::Plain, 0x0050_5050)
    } else {
        (Role::Launcher, 0x0040_2010)
    };
    let mode = args.iter().position(|arg| arg == "--mode");
    let mode = mode.and_then(|at| Mode::parse(args.get(at + 1)?));
    if let Some((mode, screen)) = mode.zip(displays::active()?.first()) {
        // Windows undoes it when this program ends.
        screen.set_mode(mode)?;
    }
    let seconds = number("--seconds")
        .or(number("--game-seconds"))
        .unwrap_or(2);
    STATE.set(Some(State {
        role,
        seconds,
        respawn: has("--respawn"),
        cover: has("--cover"),
        cover_process: RefCell::new(None),
        on_close: if has("--confirm-close") {
            OnClose::Ask
        } else if has("--ignore-close") {
            OnClose::Ignore
        } else if has("--hang") {
            OnClose::Hang
        } else {
            OnClose::End
        },
        question: Cell::new(None),
        then_game: has("--then-game"),
    }));

    unsafe {
        let class = WNDCLASSW {
            lpfnWndProc: Some(on_message),
            hInstance: GetModuleHandleW(None)?.into(),
            lpszClassName: w!("TvLauncherFakeWindow"),
            hbrBackground: CreateSolidBrush(COLORREF(color)),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            ..Default::default()
        };
        RegisterClassW(&class);
        // The launcher starts above everything, so that the proof can click it.
        let above = if role == Role::Launcher {
            WS_EX_TOPMOST
        } else if has(BEHIND) {
            WS_EX_NOACTIVATE
        } else {
            WINDOW_EX_STYLE(0)
        };
        let small = number("--small").filter(|_| role == Role::Game);
        let (width, height) = match small {
            Some(_) => (QUESTION_WIDTH, 360),
            None if has("--windowed") => (GetSystemMetrics(SM_CXSCREEN) * 3 / 4, 600),
            None => (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)),
        };
        let window = CreateWindowExW(
            above,
            class.lpszClassName,
            w!("Fake window"),
            WS_POPUP | WS_VISIBLE,
            0,
            0,
            width,
            height,
            None,
            None,
            Some(class.hInstance),
            None,
        )?;
        match role {
            Role::Launcher => {}
            Role::Game if small.is_some() => {
                SetTimer(Some(window), LARGE_TIMER, small.unwrap_or(1) * 1000, None);
            }
            Role::Game => {
                SetTimer(Some(window), CLOSE_TIMER, seconds * 1000, None);
                if has("--respawn") {
                    let before_closing = seconds.saturating_sub(1).max(1) * 1000;
                    SetTimer(Some(window), COPY_TIMER, before_closing, None);
                }
            }
            Role::Plain if has("--question") => {
                SetTimer(Some(window), CLOSE_TIMER, seconds * 1000, None);
            }
            // Long enough to reach the front, from where it may open the game.
            Role::Plain => {
                SetTimer(Some(window), GAME_TIMER, 500, None);
            }
        }
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
    Ok(())
}

fn open_steam_game() {
    let _ = Command::new(own_folder().join(STEAM_GAME).join(FILE_NAME)).spawn();
}

/// The program that covers a game, which has the front and so may give it.
fn open_cover(args: &[&str]) {
    let own = own_folder();
    // Both games are inside the folder of the proof, but not at the same depth.
    let folder = own.ancestors().map(|folder| folder.join(COVER));
    if let Some(folder) = folder.into_iter().find(|folder| folder.is_dir()) {
        let _ = Command::new(folder.join(FILE_NAME)).args(args).spawn();
    }
}

/// Opens the window where the game asks something before it closes.
fn ask(owner: HWND) {
    let window = unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("TvLauncherFakeWindow"),
            w!("Fake question"),
            WS_POPUP | WS_VISIBLE,
            200,
            200,
            QUESTION_WIDTH,
            360,
            Some(owner),
            None,
            None,
            None,
        )
    };
    with_state(|state| state.question.set(window.ok()));
}

fn own_folder() -> PathBuf {
    let own = std::env::current_exe().expect("the program knows its own path");
    own.parent().expect("a program is in a folder").to_owned()
}

/// The copy of this program in a sibling folder.
fn sibling(folder: &str) -> PathBuf {
    let own = own_folder();
    let root = own.parent().expect("runs from a folder of the proof");
    root.join(folder).join(FILE_NAME)
}

fn open(folder: &str, args: &[&str]) -> Option<Child> {
    Command::new(sibling(folder))
        .args(args)
        .creation_flags(NO_WINDOW)
        .spawn()
        .ok()
}

fn open_game(seconds: u32, respawn: bool) {
    let seconds = seconds.to_string();
    let mut args = vec!["--game", "--seconds", &seconds];
    if respawn {
        args.push("--respawn");
    }
    open("game", &args);
}

fn close_cover(state: &State) {
    if let Some(mut cover) = state.cover_process.take() {
        let _ = cover.kill();
        let _ = cover.wait();
    }
}

fn next_game() {
    with_state(|state| {
        if state.cover {
            close_cover(state);
            let seconds = state.seconds.to_string();
            state
                .cover_process
                .replace(open("cover", &["--plain", "--game-seconds", &seconds]));
        } else {
            open_game(state.seconds, state.respawn);
        }
    });
}

extern "system" fn on_message(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match message {
            WM_LBUTTONDOWN if with_state(|state| state.role) == Some(Role::Launcher) => {
                let same_place = SWP_NOMOVE | SWP_NOSIZE;
                let _ = SetWindowPos(window, Some(HWND_NOTOPMOST), 0, 0, 0, 0, same_place);
                next_game();
            }
            WM_TIMER => {
                let _ = KillTimer(Some(window), w.0);
                match w.0 {
                    SHOW_TIMER => {
                        let _ = ShowWindow(window, SW_SHOW);
                    }
                    CLOSE_TIMER => {
                        if with_state(|state| state.then_game) == Some(true) {
                            open_steam_game();
                        }
                        let _ = DestroyWindow(window);
                    }
                    COPY_TIMER | GAME_TIMER => {
                        with_state(|state| open_game(state.seconds, false));
                    }
                    LARGE_TIMER => {
                        let seconds = with_state(|state| state.seconds).unwrap_or(2).to_string();
                        let own = own_folder().join(FILE_NAME);
                        let _ = Command::new(own)
                            .args(["--game", "--seconds", &seconds])
                            .spawn();
                        // For a moment there are two, as when a real one gives way to the game.
                        SetTimer(Some(window), CLOSE_TIMER, 300, None);
                    }
                    _ => {}
                }
            }
            WM_CLOSE => match with_state(|state| (state.on_close, state.question.get())) {
                Some((OnClose::Ask, None)) => ask(window),
                Some((OnClose::Ask, Some(_)) | (OnClose::Ignore, _)) => {}
                Some((OnClose::Hang, _)) => sleep(Duration::from_secs(600)),
                _ => return DefWindowProcW(window, message, w, l),
            },
            HIDE => {
                let _ = ShowWindow(window, SW_HIDE);
                SetTimer(Some(window), SHOW_TIMER, HIDDEN.as_millis() as u32, None);
            }
            FREEZE => sleep(Duration::from_secs(600)),
            ANSWER_YES => PostQuitMessage(0),
            ANSWER_NO => {
                let question = with_state(|state| state.question.take()).flatten();
                if let Some(question) = question {
                    let _ = DestroyWindow(question);
                }
            }
            OPEN_WINDOW => open_cover(&["--question", "--windowed", "--seconds", "300"]),
            OPEN_FULL_SCREEN => open_cover(&["--question", "--seconds", "300"]),
            WM_KEYDOWN | WM_KEYUP | WM_SYSKEYDOWN | WM_SYSKEYUP
                if with_state(|state| state.role) == Some(Role::Game) =>
            {
                let mut keys = OpenOptions::new();
                let file = keys.create(true).append(true).open(own_folder().join(KEYS));
                let _ = file.and_then(|mut file| writeln!(file, "{message:#x} {:#x}", w.0));
            }
            WM_KEYDOWN if w.0 == usize::from(VK_ESCAPE.0) => {
                let _ = DestroyWindow(window);
            }
            WM_PAINT => paint(window),
            // Without the question, the game goes on.
            WM_DESTROY if window_title(window) == "Fake question" => {}
            WM_DESTROY => {
                with_state(close_cover);
                PostQuitMessage(0);
            }
            _ => return DefWindowProcW(window, message, w, l),
        }
    }
    LRESULT(0)
}

fn window_title(window: HWND) -> String {
    let mut title = [0u16; 32];
    let length = unsafe { GetWindowTextW(window, &mut title) };
    String::from_utf16_lossy(&title[..length as usize])
}

fn paint(window: HWND) {
    let text = with_state(|state| match state.role {
        Role::Launcher => "Test running, please leave the mouse and the keyboard alone",
        Role::Game => "Game",
        Role::Plain => "Another program",
    });
    let mut text: Vec<u16> = text.unwrap_or_default().encode_utf16().collect();
    unsafe {
        let mut paint = PAINTSTRUCT::default();
        let context = BeginPaint(window, &mut paint);
        let mut area = RECT::default();
        let _ = GetClientRect(window, &mut area);
        let font = CreateFontW(
            48,
            0,
            0,
            0,
            400,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            Default::default(),
            Default::default(),
            Default::default(),
            0,
            PCWSTR(w!("Segoe UI").as_ptr()),
        );
        SelectObject(context, font.into());
        SetTextColor(context, COLORREF(0x00FF_FFFF));
        SetBkMode(context, TRANSPARENT);
        DrawTextW(
            context,
            &mut text,
            &mut area,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );
        let _ = EndPaint(window, &paint);
    }
}
