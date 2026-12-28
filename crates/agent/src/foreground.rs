//! Brings a window to the front, which Windows only allows in some cases.

use std::path::PathBuf;
use std::thread::sleep;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, LPARAM, RECT};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromWindow,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput,
    VIRTUAL_KEY,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetForegroundWindow, GetWindowPlacement, GetWindowRect, GetWindowThreadProcessId,
    IsIconic, IsWindowVisible, SW_MINIMIZE, SW_RESTORE, SetForegroundWindow, ShowWindowAsync,
    WINDOWPLACEMENT,
};
use windows::core::BOOL;

use crate::processes::may_be_inside;

/// How long Windows has to obey before the next method is tried.
const PATIENCE: Duration = Duration::from_millis(300);

/// A key code that no keyboard has and no program uses.
const UNASSIGNED_KEY: VIRTUAL_KEY = VIRTUAL_KEY(0xE8);

/// A way of bringing a window to the front.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    /// Asks Windows directly.
    Plain,
    /// Minimizes the game first.
    MinimizeGame,
    /// Sends a key that does nothing first, so that Windows sees recent input from us.
    HarmlessKey,
}

/// The methods to try, in order. A running game never gets a simulated key, because of
/// anti-cheat, and only the game itself is ever minimized.
pub fn plan(front_is_game: bool, game_running: bool) -> Vec<Method> {
    match (front_is_game, game_running) {
        (true, _) => vec![Method::Plain, Method::MinimizeGame],
        (false, true) => vec![Method::Plain],
        (false, false) => vec![Method::Plain, Method::HarmlessKey],
    }
}

/// Brings `target` to the front and returns the method that worked, or `None`. `game_pids` are
/// the processes of the running game, empty if there is none. A program inside one of the `games`
/// folders never gets a key, even if it is not the game that the launcher follows.
pub fn bring_to_front(target: HWND, game_pids: &[u32], games: &[PathBuf]) -> Option<Method> {
    let front = foreground();
    if front == target {
        return Some(Method::Plain);
    }
    if unsafe { IsIconic(target) }.as_bool() {
        let _ = unsafe { ShowWindowAsync(target, SW_RESTORE) };
    }
    let front_is_game = game_pids.contains(&process_of(front));
    plan(front_is_game, !game_pids.is_empty())
        .into_iter()
        .find(|method| {
            match method {
                Method::Plain => {}
                Method::MinimizeGame => {
                    let _ = unsafe { ShowWindowAsync(front, SW_MINIMIZE) };
                    wait_until(|| foreground() != front);
                }
                Method::HarmlessKey => {
                    if may_be_inside(process_of(foreground()), games) {
                        return false;
                    }
                    press_harmless_key();
                }
            }
            let _ = unsafe { SetForegroundWindow(target) };
            wait_until(|| foreground() == target)
        })
}

/// The window in front.
pub fn foreground() -> HWND {
    unsafe { GetForegroundWindow() }
}

/// Id of the process that owns a window, or 0.
pub fn process_of(window: HWND) -> u32 {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(window, Some(&mut pid)) };
    pid
}

/// The largest visible window of a group of processes.
pub fn main_window(pids: &[u32]) -> Option<HWND> {
    let mut windows: Vec<HWND> = Vec::new();
    // Enumeration only fails if the callback stops it, and it never does.
    let _ = unsafe { EnumWindows(Some(collect), LPARAM(&raw mut windows as isize)) };
    windows
        .into_iter()
        .filter(|window| {
            pids.contains(&process_of(*window)) && unsafe { IsWindowVisible(*window) }.as_bool()
        })
        .max_by_key(|window| area(*window))
}

unsafe extern "system" fn collect(window: HWND, windows: LPARAM) -> BOOL {
    unsafe { (*(windows.0 as *mut Vec<HWND>)).push(window) };
    true.into()
}

/// Width and height of a window and of the screen where it is.
pub fn size_on_screen(window: HWND) -> ((i32, i32), (i32, i32)) {
    let size = |rect: RECT| (rect.right - rect.left, rect.bottom - rect.top);
    let mut screen = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    unsafe {
        let _ = GetMonitorInfoW(
            MonitorFromWindow(window, MONITOR_DEFAULTTOPRIMARY),
            &mut screen,
        );
    }
    (size(rect_of(window)), size(screen.rcMonitor))
}

/// Where a window is, or where it goes back to if it is minimized. Empty if it closed meanwhile.
fn rect_of(window: HWND) -> RECT {
    let mut rect = RECT::default();
    let mut placement = WINDOWPLACEMENT {
        length: size_of::<WINDOWPLACEMENT>() as u32,
        ..Default::default()
    };
    unsafe {
        if IsIconic(window).as_bool() && GetWindowPlacement(window, &mut placement).is_ok() {
            return placement.rcNormalPosition;
        }
        let _ = GetWindowRect(window, &mut rect);
    }
    rect
}

fn area(window: HWND) -> i64 {
    let rect = rect_of(window);
    i64::from(rect.right - rect.left) * i64::from(rect.bottom - rect.top)
}

fn press_harmless_key() {
    let event = |flags: KEYBD_EVENT_FLAGS| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: UNASSIGNED_KEY,
                dwFlags: flags,
                ..Default::default()
            },
        },
    };
    let events = [event(KEYBD_EVENT_FLAGS(0)), event(KEYEVENTF_KEYUP)];
    unsafe { SendInput(&events, size_of::<INPUT>() as i32) };
}

fn wait_until(done: impl Fn() -> bool) -> bool {
    let start = Instant::now();
    while start.elapsed() < PATIENCE {
        if done() {
            return true;
        }
        sleep(Duration::from_millis(5));
    }
    done()
}
#[cfg(test)]
mod tests {
    use super::Method::*;
    use super::*;

    #[test]
    fn running_game_is_minimized_and_gets_no_key() {
        assert_eq!(plan(true, true), [Plain, MinimizeGame]);
    }

    #[test]
    fn another_program_in_front_is_never_minimized() {
        assert_eq!(plan(false, false), [Plain, HarmlessKey]);
        assert_eq!(plan(false, true), [Plain]);
    }
}
