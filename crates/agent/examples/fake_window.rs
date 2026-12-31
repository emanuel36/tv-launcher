//! Fake launcher, game and program for the proof of coming back to the front. Never shipped.
//!
//! `tv-agent prove-return` copies it into three sibling folders, `launcher`, `game` and `cover`, so
//! that each one is found by its folder, as a real game is.
//!
//! `tv-agent prove-round-trip` uses it as the games and as Steam. Real games get no arguments, so
//! without them it reads `args.txt`, next to it.
//!
//! - `steam://rungameid/<id>`: acts as Steam, which takes a second to open the game, or to ask
//!   something in a window of its own if there is a `question.txt` next to it.
//! - `--game --small <n> --seconds <n>`: a small window first, then the game in another process.
//! - `--launcher --game-seconds <n> [--respawn] [--cover]`: opens a game on each click.
//! - `--game --seconds <n> [--respawn]`: closes by itself. With `--respawn`, a copy starts first.
//! - `--plain --game-seconds <n>`: stays open between the launcher and the game it opens.

use std::cell::RefCell;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command};
use std::thread::sleep;
use std::time::Duration;

use tv_agent::prove_return::FILE_NAME;
use tv_agent::prove_round_trip::{QUESTION, STEAM_GAME};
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
        if std::fs::remove_file(own_folder().join(QUESTION)).is_err() {
            let _ = Command::new(own_folder().join(STEAM_GAME).join(FILE_NAME)).spawn();
            return Ok(());
        }
        // Longer than the launcher waits before its message.
        args = ["steam", "--question", "--seconds", "75"]
            .map(str::to_owned)
            .into();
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
    let seconds = number("--seconds")
        .or(number("--game-seconds"))
        .unwrap_or(2);
    STATE.set(Some(State {
        role,
        seconds,
        respawn: has("--respawn"),
        cover: has("--cover"),
        cover_process: RefCell::new(None),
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
        } else {
            WINDOW_EX_STYLE(0)
        };
        let small = number("--small").filter(|_| role == Role::Game);
        let (width, height) = match small {
            Some(_) => (640, 360),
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
                    CLOSE_TIMER => {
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
            WM_KEYDOWN if w.0 == usize::from(VK_ESCAPE.0) => {
                let _ = DestroyWindow(window);
            }
            WM_PAINT => paint(window),
            WM_DESTROY => {
                with_state(close_cover);
                PostQuitMessage(0);
            }
            _ => return DefWindowProcW(window, message, w, l),
        }
    }
    LRESULT(0)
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
