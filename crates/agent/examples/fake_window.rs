//! Fake launcher, game and program for the proof of coming back to the front. Never shipped.
//!
//! `tv-agent prove-return` copies it into three sibling folders, `launcher`, `game` and `cover`, so
//! that each one is found by its folder, as a real game is.
//!
//! - `--launcher --game-seconds <n> [--respawn] [--cover]`: waits for a click, then opens a game.
//!   After that, it opens another one each time the agent asks.
//! - `--game --seconds <n> [--respawn]`: closes by itself. With `--respawn`, a copy starts first.
//! - `--plain --game-seconds <n>`: stays open between the launcher and the game it opens.

use std::cell::{Cell, RefCell};
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command};

use tv_agent::prove_return::{FILE_NAME, NEXT_GAME};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateFontW, CreateSolidBrush, DEFAULT_CHARSET, DT_CENTER, DT_SINGLELINE,
    DT_VCENTER, DrawTextW, EndPaint, InvalidateRect, PAINTSTRUCT, SelectObject, SetBkMode,
    SetTextColor, TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::VK_ESCAPE;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

const NO_WINDOW: u32 = 0x0800_0000;
const CLOSE_TIMER: usize = 1;
const COPY_TIMER: usize = 2;
const GAME_TIMER: usize = 3;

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
    waiting_for_click: Cell<bool>,
    cover_process: RefCell<Option<Child>>,
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

fn with_state<T>(action: impl FnOnce(&State) -> T) -> Option<T> {
    STATE.with_borrow(|state| state.as_ref().map(action))
}

fn main() -> windows::core::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let has = |name: &str| args.iter().any(|arg| arg == name);
    let number = |name: &str| {
        let at = args.iter().position(|arg| arg == name)?;
        args.get(at + 1)?.parse().ok()
    };
    let (role, color) = if has("--game") {
        (Role::Game, 0x0020_1060)
    } else if has("--plain") {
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
        waiting_for_click: Cell::new(role == Role::Launcher),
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
        // The launcher starts above everything, so that the user can see it and click it.
        let above = if role == Role::Launcher {
            WS_EX_TOPMOST
        } else {
            WINDOW_EX_STYLE(0)
        };
        let window = CreateWindowExW(
            above,
            class.lpszClassName,
            w!("Fake window"),
            WS_POPUP | WS_VISIBLE,
            0,
            0,
            GetSystemMetrics(SM_CXSCREEN),
            GetSystemMetrics(SM_CYSCREEN),
            None,
            None,
            Some(class.hInstance),
            None,
        )?;
        match role {
            Role::Launcher => {}
            Role::Game => {
                SetTimer(Some(window), CLOSE_TIMER, seconds * 1000, None);
                if has("--respawn") {
                    let before_closing = seconds.saturating_sub(1).max(1) * 1000;
                    SetTimer(Some(window), COPY_TIMER, before_closing, None);
                }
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

/// The copy of this program in a sibling folder.
fn sibling(folder: &str) -> PathBuf {
    let own = std::env::current_exe().expect("the program knows its own path");
    let root = own
        .parent()
        .and_then(|p| p.parent())
        .expect("runs from a folder of the proof");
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
            WM_LBUTTONDOWN => {
                let first = with_state(|state| state.waiting_for_click.replace(false));
                if first == Some(true) {
                    let same_place = SWP_NOMOVE | SWP_NOSIZE;
                    let _ = SetWindowPos(window, Some(HWND_NOTOPMOST), 0, 0, 0, 0, same_place);
                    let _ = InvalidateRect(Some(window), None, true);
                    next_game();
                }
            }
            NEXT_GAME => next_game(),
            WM_TIMER => {
                let _ = KillTimer(Some(window), w.0);
                match w.0 {
                    CLOSE_TIMER => {
                        let _ = DestroyWindow(window);
                    }
                    COPY_TIMER | GAME_TIMER => {
                        with_state(|state| open_game(state.seconds, false));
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
        Role::Launcher if state.waiting_for_click.get() => {
            "Click once to start, then leave the mouse and the keyboard alone"
        }
        Role::Launcher => "Launcher",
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
