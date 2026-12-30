//! The icon next to the clock of Windows, with its menu.

use std::cell::OnceCell;
use std::sync::mpsc::{Sender, channel};
use std::thread::{self, JoinHandle};

use tv_core::labels::Label;
use tv_core::texts::Language;
use windows::Win32::Foundation::{E_UNEXPECTED, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForSystem, GetSystemMetricsForDpi,
    SetThreadDpiAwarenessContext,
};
use windows::Win32::UI::Shell::{
    NIF_ICON, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NIM_SETVERSION,
    NIN_SELECT, NINF_KEY, NOTIFYICON_VERSION_4, NOTIFYICONDATAW, Shell_NotifyIconW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    ASFW_ANY, AllowSetForegroundWindow, AppendMenuW, CreatePopupMenu, CreateWindowExW,
    DefWindowProcW, DestroyIcon, DestroyMenu, DispatchMessageW, FindWindowW, GetMessageW, HICON,
    HMENU, IMAGE_ICON, KillTimer, LR_DEFAULTCOLOR, LoadImageW, MF_CHECKED, MF_SEPARATOR, MF_STRING,
    MSG, PostMessageW, PostQuitMessage, RegisterClassW, RegisterWindowMessageW, SM_CXSMICON,
    SetForegroundWindow, SetMenuDefaultItem, SetTimer, TPM_RIGHTBUTTON, TrackPopupMenu,
    WINDOW_EX_STYLE, WM_APP, WM_CLOSE, WM_COMMAND, WM_CONTEXTMENU, WM_DESTROY, WM_NULL, WM_TIMER,
    WNDCLASSW, WS_POPUP,
};
use windows::core::{HSTRING, PCWSTR, Result, w};

use crate::startup::NAME;

/// What the user asks of the launcher from the tray.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    Open,
    Settings,
    ChooseGames,
    /// Whether it starts with Windows, which changes to the opposite.
    Startup,
    Quit,
}

/// In the order of the menu. The number of each one there is its place here, from 1.
const CHOICES: [Choice; 5] = [
    Choice::Open,
    Choice::Settings,
    Choice::ChooseGames,
    Choice::Startup,
    Choice::Quit,
];

impl Choice {
    fn label(self) -> Label {
        match self {
            Self::Open => Label::Open,
            Self::Settings => Label::Settings,
            Self::ChooseGames => Label::ChooseGames,
            Self::Startup => Label::Startup,
            Self::Quit => Label::Quit,
        }
    }
}

/// How the menu is when it opens.
#[derive(Clone, Copy, Debug)]
pub struct Look {
    pub language: Language,
    pub starts_with_windows: bool,
}

const CLASS: PCWSTR = w!("TvLauncherTray");
/// What Windows sends about the icon.
const ABOUT_ICON: u32 = WM_APP + 1;
/// The icon was chosen with the keyboard.
const BY_KEYBOARD: u32 = NIN_SELECT | NINF_KEY;
/// Number of the icon in this program.
const ICON: u32 = 1;
/// How long until the icon is tried again, in milliseconds. At sign in, the taskbar may be late.
const TRY_AGAIN: u32 = 2000;

/// The icon goes away with this.
pub struct Tray {
    window: isize,
    thread: Option<JoinHandle<()>>,
}

impl Drop for Tray {
    fn drop(&mut self) {
        let window = HWND(self.window as *mut _);
        let is_told = unsafe { PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0)) };
        if let Some(thread) = self.thread.take().filter(|_| is_told.is_ok()) {
            let _ = thread.join();
        }
    }
}

struct Inner {
    look: Box<dyn Fn() -> Look>,
    tell: Box<dyn Fn(Choice)>,
    /// Windows sends it when there is a new taskbar, without the icons of the old one.
    has_new_taskbar: u32,
}

thread_local! {
    static INNER: OnceCell<Inner> = const { OnceCell::new() };
}

/// Chooses something of the menu of the launcher that is running, as Windows does after a click.
pub fn choose(choice: Choice) -> Result<()> {
    let index = CHOICES.iter().position(|it| *it == choice);
    let id = WPARAM(index.map_or(0, |index| index + 1));
    unsafe {
        let window = FindWindowW(CLASS, None)?;
        // As a click does, so that the launcher may come to the front.
        let _ = AllowSetForegroundWindow(ASFW_ANY);
        PostMessageW(Some(window), WM_COMMAND, id, LPARAM(0))
    }
}

/// Shows the icon in a thread of its own, and calls `tell` there with what the user chooses.
pub fn start(
    look: impl Fn() -> Look + Send + 'static,
    tell: impl Fn(Choice) + Send + 'static,
) -> Result<Tray> {
    let (sender, ready) = channel();
    let thread = thread::spawn(move || run(Box::new(look), Box::new(tell), &sender));
    let window = ready.recv().unwrap_or_else(|_| Err(E_UNEXPECTED.into()))?;
    Ok(Tray {
        window,
        thread: Some(thread),
    })
}

fn run(look: Box<dyn Fn() -> Look>, tell: Box<dyn Fn(Choice)>, ready: &Sender<Result<isize>>) {
    unsafe {
        // Otherwise the menu is blurred on a display with a scale.
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let inner = Inner {
            look,
            tell,
            has_new_taskbar: RegisterWindowMessageW(w!("TaskbarCreated")),
        };
        let _ = INNER.with(|it| it.set(inner));
        let window = create_window();
        let _ = ready.send(window.clone().map(|window| window.0 as isize));
        let Ok(window) = window else { return };
        // The launcher does not wait for this, as the taskbar may take seconds to answer.
        add(window);
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).0 > 0 {
            DispatchMessageW(&message);
        }
    }
}

unsafe fn create_window() -> Result<HWND> {
    unsafe {
        let instance = GetModuleHandleW(None)?;
        let class = WNDCLASSW {
            lpfnWndProc: Some(hear),
            hInstance: instance.into(),
            lpszClassName: CLASS,
            ..Default::default()
        };
        RegisterClassW(&class);
        // Windows that only get messages do not hear of a new taskbar, so this is a real one.
        let (none, style) = (WINDOW_EX_STYLE::default(), WS_POPUP);
        let instance = Some(instance.into());
        CreateWindowExW(
            none, CLASS, None, style, 0, 0, 0, 0, None, None, instance, None,
        )
    }
}

fn icon_data(window: HWND) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: window,
        uID: ICON,
        ..Default::default()
    }
}

/// Puts the icon there, now or as soon as there is a taskbar.
unsafe fn add(window: HWND) {
    let mut data = icon_data(window);
    data.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP | NIF_SHOWTIP;
    data.uCallbackMessage = ABOUT_ICON;
    for (to, from) in data.szTip.iter_mut().zip(NAME.encode_utf16()) {
        *to = from;
    }
    unsafe {
        data.hIcon = load_icon().unwrap_or_default();
        // Windows may have added it before, and only answered too late.
        let is_there = Shell_NotifyIconW(NIM_ADD, &data).as_bool()
            || Shell_NotifyIconW(NIM_MODIFY, &data).as_bool();
        if is_there {
            let _ = KillTimer(Some(window), 1);
            data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
            let _ = Shell_NotifyIconW(NIM_SETVERSION, &data);
        } else {
            SetTimer(Some(window), 1, TRY_AGAIN, None);
        }
        // Windows keeps a copy.
        let _ = DestroyIcon(data.hIcon);
    }
}

/// The icon of this program, in the size of the tray.
unsafe fn load_icon() -> Result<HICON> {
    unsafe {
        let instance = GetModuleHandleW(None)?;
        let size = GetSystemMetricsForDpi(SM_CXSMICON, GetDpiForSystem());
        // `winresource` gives it this number.
        let name = PCWSTR(std::ptr::without_provenance(1));
        let flags = LR_DEFAULTCOLOR;
        let icon = LoadImageW(Some(instance.into()), name, IMAGE_ICON, size, size, flags)?;
        Ok(HICON(icon.0))
    }
}

fn create_menu(look: Look) -> Result<HMENU> {
    unsafe {
        let menu = CreatePopupMenu()?;
        for (index, choice) in CHOICES.into_iter().enumerate() {
            if matches!(choice, Choice::Startup | Choice::Quit) {
                AppendMenuW(menu, MF_SEPARATOR, 0, None)?;
            }
            let is_checked = choice == Choice::Startup && look.starts_with_windows;
            let checked = if is_checked { MF_CHECKED } else { MF_STRING };
            let text = HSTRING::from(choice.label().text(look.language));
            AppendMenuW(menu, MF_STRING | checked, index + 1, &text)?;
        }
        // What a click on the icon does.
        SetMenuDefaultItem(menu, 1, 0)?;
        Ok(menu)
    }
}

/// Shows the menu at a point of the screen, until the user chooses or leaves it.
unsafe fn show_menu(window: HWND, look: Look, x: i32, y: i32) {
    let Ok(menu) = create_menu(look) else {
        return;
    };
    unsafe {
        // Without both of these, a click elsewhere does not close it.
        let _ = SetForegroundWindow(window);
        let _ = TrackPopupMenu(menu, TPM_RIGHTBUTTON, x, y, None, window, None);
        let _ = PostMessageW(Some(window), WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(menu);
    }
}

extern "system" fn hear(window: HWND, message: u32, first: WPARAM, second: LPARAM) -> LRESULT {
    INNER.with(|inner| {
        // It is there before the window is.
        let Some(inner) = inner.get() else { return };
        match message {
            ABOUT_ICON => match second.0 as u32 & 0xffff {
                NIN_SELECT | BY_KEYBOARD => (inner.tell)(Choice::Open),
                WM_CONTEXTMENU => {
                    // Displays on the left of the main one, or above it, have negative places.
                    let [x, y] = [first.0, first.0 >> 16].map(|it| i32::from(it as u16 as i16));
                    unsafe { show_menu(window, (inner.look)(), x, y) };
                }
                _ => {}
            },
            WM_COMMAND => {
                let index = (first.0 & 0xffff).checked_sub(1);
                if let Some(choice) = index.and_then(|index| CHOICES.get(index)) {
                    (inner.tell)(*choice);
                }
            }
            WM_TIMER => unsafe { add(window) },
            WM_DESTROY => unsafe {
                let _ = Shell_NotifyIconW(NIM_DELETE, &icon_data(window));
                PostQuitMessage(0);
            },
            _ if message == inner.has_new_taskbar => unsafe { add(window) },
            _ => {}
        }
    });
    unsafe { DefWindowProcW(window, message, first, second) }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use windows::Win32::UI::WindowsAndMessaging::{
        GetMenuItemCount, GetMenuState, GetMenuStringW, IsWindow, MF_BYCOMMAND, MF_BYPOSITION,
    };

    use super::*;

    #[test]
    fn clicks_and_choices_are_told_until_it_goes_away() {
        let (sender, heard) = channel();
        let look = || Look {
            language: Language::English,
            starts_with_windows: false,
        };
        let tray = start(look, move |choice| sender.send(choice).unwrap()).unwrap();
        let window = HWND(tray.window as *mut _);
        let post = |message, first, second| {
            unsafe { PostMessageW(Some(window), message, WPARAM(first), LPARAM(second)) }.unwrap();
        };
        let next = || heard.recv_timeout(Duration::from_secs(5)).ok();
        post(ABOUT_ICON, 0, (ICON << 16 | NIN_SELECT) as isize);
        assert_eq!(next(), Some(Choice::Open));
        for (index, choice) in CHOICES.into_iter().enumerate() {
            // One that is not there changes nothing.
            post(WM_COMMAND, 77, 0);
            post(WM_COMMAND, index + 1, 0);
            assert_eq!(next(), Some(choice));
        }
        drop(tray);
        assert!(!unsafe { IsWindow(Some(window)) }.as_bool());
        assert_eq!(next(), None);
    }

    #[test]
    fn the_menu_follows_the_launcher() {
        for is_on in [false, true] {
            let menu = create_menu(Look {
                language: Language::Portuguese,
                starts_with_windows: is_on,
            })
            .unwrap();
            let count = unsafe { GetMenuItemCount(Some(menu)) };
            let text = |place| {
                let mut buffer = [0; 64];
                let by = MF_BYPOSITION;
                let length =
                    unsafe { GetMenuStringW(menu, place as u32, Some(&mut buffer), by) } as usize;
                String::from_utf16_lossy(&buffer[..length])
            };
            let texts: Vec<String> = (0..count).map(text).filter(|it| !it.is_empty()).collect();
            let expected = [
                "Abrir",
                "Configurações",
                "Escolher jogos",
                "Iniciar com o Windows",
                "Encerrar",
            ];
            assert_eq!(texts, expected);
            let state = unsafe { GetMenuState(menu, 4, MF_BYCOMMAND) };
            assert_eq!(state & MF_CHECKED.0 != 0, is_on);
            unsafe { DestroyMenu(menu) }.unwrap();
        }
    }
}
