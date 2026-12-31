//! Brings a window to the front, which Windows only allows in some cases.

use std::path::PathBuf;
use std::thread::sleep;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromWindow,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput,
    VIRTUAL_KEY,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GWL_EXSTYLE, GWL_STYLE, GetClassNameW, GetForegroundWindow, GetShellWindow,
    GetWindowLongPtrW, GetWindowPlacement, GetWindowRect, GetWindowThreadProcessId, HWND_BOTTOM,
    HWND_NOTOPMOST, HWND_TOPMOST, IsHungAppWindow, IsIconic, IsWindowVisible, PostMessageW,
    SC_MINIMIZE, SW_MINIMIZE, SW_RESTORE, SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE, SWP_NOMOVE,
    SWP_NOSIZE, SWP_NOZORDER, SetForegroundWindow, SetWindowPos, ShowWindowAsync, WINDOWPLACEMENT,
    WM_SYSCOMMAND, WS_CAPTION, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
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
    /// Minimizes what is in front first.
    Minimize,
    /// Sends a key that does nothing first, so that Windows sees recent input from us.
    HarmlessKey,
}

/// Who wants the window in front.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Asked {
    /// The user called the launcher.
    ByUser,
    /// The launcher comes back by itself, as when a game ends.
    #[default]
    ByItself,
}

/// What is in front.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrontKind {
    /// The running game.
    Game,
    /// Something in full screen, or from the folder of another game.
    Taken,
    /// The desktop, the taskbar or nothing.
    Desktop,
    Other,
}

/// How an attempt to bring a window to the front went.
#[derive(Clone, Copy, Debug, Default)]
pub struct Attempt {
    /// The method that worked.
    pub method: Option<Method>,
    /// The window that was minimized, even if that did not help.
    pub minimized: Option<HWND>,
}

/// The methods to try, in order. A running game never gets a simulated key, because of anti-cheat.
/// Only the game is minimized without the user asking for the launcher, and never the desktop.
pub fn plan(front: FrontKind, game_running: bool, asked: Asked) -> Vec<Method> {
    use Method::*;
    match (front, asked) {
        (FrontKind::Game, _) | (FrontKind::Taken, Asked::ByUser) => vec![Plain, Minimize],
        (FrontKind::Other, Asked::ByUser) if game_running => vec![Plain, Minimize],
        _ if game_running => vec![Plain],
        _ => vec![Plain, HarmlessKey],
    }
}

/// Brings `target` to the front. `game_pids` are the processes of the running game, empty if there
/// is none. A program inside one of the `games` folders never gets a key, even if it is not the
/// game that the launcher follows.
pub fn bring_to_front(target: HWND, game_pids: &[u32], games: &[PathBuf], asked: Asked) -> Attempt {
    let front = foreground();
    if front == target {
        return Attempt {
            method: Some(Method::Plain),
            minimized: None,
        };
    }
    if unsafe { IsIconic(target) }.as_bool() {
        restore(target);
    }
    let kind = if is_of(front, game_pids) {
        FrontKind::Game
    } else if is_desktop(front) {
        FrontKind::Desktop
    } else if is_full_screen(front) || may_be_inside(process_of(front), games) {
        FrontKind::Taken
    } else {
        FrontKind::Other
    };
    let mut minimized = None;
    let method = plan(kind, !game_pids.is_empty(), asked)
        .into_iter()
        .find(|method| {
            match method {
                Method::Plain => {}
                Method::Minimize => {
                    minimize_front(front);
                    minimized = Some(front);
                    wait_until(|| foreground() != front);
                }
                Method::HarmlessKey => {
                    // Something else may have come to the front meanwhile.
                    let now = foreground();
                    if may_be_inside(process_of(now), games)
                        || (asked == Asked::ByUser && is_full_screen(now))
                    {
                        return false;
                    }
                    press_harmless_key();
                }
            }
            let _ = unsafe { SetForegroundWindow(target) };
            wait_until(|| foreground() == target)
        });
    Attempt { method, minimized }
}

/// Minimizes the window in front, also if its program does not answer. Windows then shows a window
/// of its own in that place, and only obeys to what its minimize button does.
fn minimize_front(front: HWND) {
    if !unsafe { IsHungAppWindow(front) }.as_bool() {
        return minimize(front);
    }
    let press_button = |window: HWND| {
        let button = WPARAM(SC_MINIMIZE as usize);
        let _ = unsafe { PostMessageW(Some(window), WM_SYSCOMMAND, button, LPARAM(0)) };
    };
    press_button(front);
    if !is_stand_in(front) && wait_until(|| is_stand_in(foreground())) {
        press_button(foreground());
    }
}

/// Whether a window is the one that Windows shows for a program that does not answer.
fn is_stand_in(window: HWND) -> bool {
    class_of(window) == "Ghost"
}

/// Takes a window out of the way.
pub fn minimize(window: HWND) {
    let _ = unsafe { ShowWindowAsync(window, SW_MINIMIZE) };
}

/// Makes a window cover its screen again, after the screen changed its size. Returns whether it had
/// to change.
pub fn fill_screen(window: HWND) -> bool {
    let (rect, screen) = (rect_of(window), screen_of(window));
    if rect == screen || unsafe { IsIconic(window) }.as_bool() {
        return false;
    }
    let (width, height) = (screen.right - screen.left, screen.bottom - screen.top);
    let flags = SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS;
    unsafe { SetWindowPos(window, None, screen.left, screen.top, width, height, flags) }.is_ok()
}

/// Corner of the screen where a window is.
pub fn corner_of(window: HWND) -> (i32, i32) {
    let screen = screen_of(window);
    (screen.left, screen.top)
}

/// Brings back a window that was minimized.
pub fn restore(window: HWND) {
    let _ = unsafe { ShowWindowAsync(window, SW_RESTORE) };
}

/// Keeps a window above the others, or stops doing so, without giving it the front.
pub fn keep_above(window: HWND, above: bool) {
    if above {
        place(window, HWND_TOPMOST);
        return;
    }
    place(window, HWND_NOTOPMOST);
    // That leaves it above every other normal window, and so over the one in front.
    let front = foreground();
    let is_topmost = unsafe { GetWindowLongPtrW(front, GWL_EXSTYLE) } as u32 & WS_EX_TOPMOST.0 != 0;
    if front != window && !is_desktop(front) && !is_topmost {
        go_behind(window, front);
    }
}

/// Puts a window right behind another one. Windows refuses it if the other is of a program that
/// runs as administrator, and then it goes behind all of them, as it would cover that program.
fn go_behind(window: HWND, front: HWND) {
    if !place(window, front) {
        place(window, HWND_BOTTOM);
    }
}

/// Puts a window after another one, or in one of the places that Windows names, without giving it
/// the front. Returns whether Windows allowed it.
fn place(window: HWND, after: HWND) -> bool {
    let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS;
    unsafe { SetWindowPos(window, Some(after), 0, 0, 0, 0, flags) }.is_ok()
}

/// Whether a window is the desktop, the taskbar or nothing at all.
fn is_desktop(window: HWND) -> bool {
    window.is_invalid()
        || window == unsafe { GetShellWindow() }
        || ["Progman", "WorkerW", "Shell_TrayWnd"].contains(&class_of(window).as_str())
}

fn class_of(window: HWND) -> String {
    let mut name = [0u16; 64];
    let length = unsafe { GetClassNameW(window, &mut name) };
    String::from_utf16_lossy(&name[..usize::try_from(length).unwrap_or(0)])
}

/// Whether a window covers its whole screen and has no title bar.
pub fn is_full_screen(window: HWND) -> bool {
    let style = unsafe { GetWindowLongPtrW(window, GWL_STYLE) } as u32;
    let ((width, height), (screen_width, screen_height)) = size_on_screen(window);
    !is_desktop(window)
        && !unsafe { IsIconic(window) }.as_bool()
        && style & WS_CAPTION.0 != WS_CAPTION.0
        && width >= screen_width
        && height >= screen_height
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

/// Whether a window is of one of these processes. While a program does not answer, Windows may show
/// a window of its own in the place of the one of that program.
pub fn is_of(window: HWND, pids: &[u32]) -> bool {
    let is_hung =
        |it: HWND| pids.contains(&process_of(it)) && unsafe { IsHungAppWindow(it) }.as_bool();
    pids.contains(&process_of(window))
        || (is_stand_in(window) && every_window().into_iter().any(is_hung))
}

/// The largest visible window of a group of processes.
pub fn main_window(pids: &[u32]) -> Option<HWND> {
    windows_of(pids)
        .into_iter()
        .max_by_key(|window| area(*window))
}

/// The window of the interface, once it is visible. The library that draws it has a small one of
/// its own, which is not to be moved.
pub fn window_of_ui(pid: u32) -> Option<HWND> {
    let is_tool = |window: HWND| {
        let style = unsafe { GetWindowLongPtrW(window, GWL_EXSTYLE) } as u32;
        style & WS_EX_TOOLWINDOW.0 != 0
    };
    windows_of(&[pid]).into_iter().find(|it| !is_tool(*it))
}

/// The visible windows of a group of processes.
pub fn windows_of(pids: &[u32]) -> Vec<HWND> {
    let mut windows = all_windows();
    windows.retain(|window| pids.contains(&process_of(*window)));
    windows
}

/// Every visible window, from the one on top to the one at the bottom.
pub fn all_windows() -> Vec<HWND> {
    let mut windows = every_window();
    windows.retain(|window| unsafe { IsWindowVisible(*window) }.as_bool());
    windows
}

fn every_window() -> Vec<HWND> {
    let mut windows: Vec<HWND> = Vec::new();
    // Enumeration only fails if the callback stops it, and it never does.
    let _ = unsafe { EnumWindows(Some(collect), LPARAM(&raw mut windows as isize)) };
    windows
}

unsafe extern "system" fn collect(window: HWND, windows: LPARAM) -> BOOL {
    unsafe { (*(windows.0 as *mut Vec<HWND>)).push(window) };
    true.into()
}

/// Width and height of a window and of the screen where it is.
pub fn size_on_screen(window: HWND) -> ((i32, i32), (i32, i32)) {
    let size = |rect: RECT| (rect.right - rect.left, rect.bottom - rect.top);
    (size(rect_of(window)), size(screen_of(window)))
}

/// The screen where a window is.
fn screen_of(window: HWND) -> RECT {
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
    screen.rcMonitor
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
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, HWND_TOP, WINDOW_EX_STYLE, WS_POPUP,
    };
    use windows::core::w;

    use super::Method::*;
    use super::*;

    #[test]
    fn a_call_minimizes_what_is_in_front() {
        use Asked::ByUser;
        for running in [true, false] {
            assert_eq!(plan(FrontKind::Game, running, ByUser), [Plain, Minimize]);
            assert_eq!(plan(FrontKind::Taken, running, ByUser), [Plain, Minimize]);
        }
        assert_eq!(plan(FrontKind::Other, true, ByUser), [Plain, Minimize]);
        assert_eq!(plan(FrontKind::Other, false, ByUser), [Plain, HarmlessKey]);
        // The desktop is never minimized.
        assert_eq!(plan(FrontKind::Desktop, true, ByUser), [Plain]);
        assert_eq!(
            plan(FrontKind::Desktop, false, ByUser),
            [Plain, HarmlessKey]
        );
    }

    #[test]
    fn by_itself_only_the_game_is_minimized() {
        use Asked::ByItself;
        assert_eq!(plan(FrontKind::Game, true, ByItself), [Plain, Minimize]);
        for front in [FrontKind::Taken, FrontKind::Desktop, FrontKind::Other] {
            assert_eq!(plan(front, true, ByItself), [Plain]);
            assert_eq!(plan(front, false, ByItself), [Plain, HarmlessKey]);
        }
    }

    #[test]
    fn a_running_game_never_gets_a_key() {
        use FrontKind::*;
        for asked in [Asked::ByUser, Asked::ByItself] {
            for front in [Game, Taken, Desktop, Other] {
                assert!(!plan(front, true, asked).contains(&HarmlessKey));
            }
        }
    }

    #[test]
    fn the_desktop_is_not_a_program_in_full_screen() {
        let desktop = unsafe { GetShellWindow() };
        assert!(is_desktop(desktop) && !is_full_screen(desktop));
        assert!(is_desktop(HWND::default()));
    }

    /// A window that is never shown.
    fn new_window() -> HWND {
        let (class, style) = (w!("STATIC"), WS_POPUP);
        let ex = WINDOW_EX_STYLE(0);
        unsafe { CreateWindowExW(ex, class, None, style, 0, 0, 9, 9, None, None, None, None) }
            .unwrap()
    }

    fn is_below(window: HWND, other: HWND) -> bool {
        let windows = every_window();
        let place = |it| windows.iter().position(|window| *window == it).unwrap();
        place(window) > place(other)
    }

    #[test]
    fn it_leaves_the_screen_even_if_windows_refuses_the_place() {
        let (game, launcher, gone) = (new_window(), new_window(), new_window());
        unsafe { DestroyWindow(gone) }.unwrap();
        place(launcher, HWND_TOP);
        go_behind(launcher, game);
        assert!(is_below(launcher, game));

        place(launcher, HWND_TOP);
        assert!(!is_below(launcher, game));
        // As with the window of a game that runs as administrator.
        assert!(!place(launcher, gone));
        go_behind(launcher, gone);
        assert!(is_below(launcher, game));
        for window in [game, launcher] {
            unsafe { DestroyWindow(window) }.unwrap();
        }
    }
}
