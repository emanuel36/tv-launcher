//! Small questions to Windows.

use std::path::{Path, PathBuf};
use std::time::Duration;

use tv_core::texts::Language;
use windows::Win32::Foundation::{
    CloseHandle, ERROR_ALREADY_EXISTS, ERROR_SUCCESS, GetLastError, HANDLE, POINT,
};
use windows::Win32::Globalization::{GetUserPreferredUILanguages, MUI_LANGUAGE_NAME};
use windows::Win32::System::Com::{
    COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoUninitialize,
};
use windows::Win32::System::Power::{
    ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED, SetThreadExecutionState,
};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_SZ, RegGetValueW};
use windows::Win32::System::Threading::{
    CreateMutexW, OpenMutexW, SYNCHRONIZATION_SYNCHRONIZE, SetProcessShutdownParameters,
};
use windows::Win32::System::WindowsProgramming::QueryUnbiasedInterruptTimePrecise;
use windows::Win32::UI::Shell::{
    SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SHELLEXECUTEINFOW, ShellExecuteExW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, GetSystemMetrics, MB_ICONERROR, MB_SETFOREGROUND, MessageBoxW, SM_SHUTTINGDOWN,
    SW_SHOWNORMAL,
};
use windows::core::{HSTRING, PCWSTR, PWSTR, Result, w};

/// The folder where Steam is, if it is installed.
pub fn steam_folder() -> Option<PathBuf> {
    let mut buffer = [0u16; 1024];
    let mut bytes = size_of_val(&buffer) as u32;
    let result = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!(r"Software\Valve\Steam"),
            w!("SteamPath"),
            RRF_RT_REG_SZ,
            None,
            Some(buffer.as_mut_ptr().cast()),
            Some(&mut bytes),
        )
    };
    if result != ERROR_SUCCESS {
        return None;
    }
    let text = String::from_utf16_lossy(&buffer[..bytes as usize / 2]);
    // Steam writes it with the slashes of other systems.
    let folder = PathBuf::from(text.trim_end_matches('\0').replace('/', r"\"));
    folder.is_dir().then_some(folder)
}

/// Where the pointer of the mouse is, or `None` while Windows shows a screen of its own.
pub fn pointer() -> Option<(i32, i32)> {
    let mut point = POINT::default();
    unsafe { GetCursorPos(&mut point) }.ok()?;
    Some((point.x, point.y))
}

/// Tells Windows that someone is here, as it does not count the controller. The screen then stays
/// on for as long as after a press of a key.
pub fn keep_awake() {
    unsafe { SetThreadExecutionState(ES_DISPLAY_REQUIRED | ES_SYSTEM_REQUIRED) };
}

/// Time since Windows started, without what the PC slept.
pub fn awake_time() -> Duration {
    // In tenths of a microsecond.
    Duration::from_nanos(unsafe { QueryUnbiasedInterruptTimePrecise() } * 100)
}

/// Marks this as the only copy of the launcher until the program ends. Returns `None` if there is
/// another one.
pub fn only_copy() -> Option<HANDLE> {
    let mutex = unsafe { CreateMutexW(None, false, w!(r"Local\TvLauncherAgent")) }.ok()?;
    // Windows gives the same mutex to both, and only this tells them apart.
    (unsafe { GetLastError() } != ERROR_ALREADY_EXISTS).then_some(mutex)
}

/// Whether Windows is ending, even if it did not tell this program yet.
pub fn is_ending() -> bool {
    unsafe { GetSystemMetrics(SM_SHUTTINGDOWN) != 0 }
}

/// Asks Windows to end this program after the others, as one of them may still stop it.
pub fn end_after_others() {
    // The others have 0x280. Without it, the order is just not known.
    let _ = unsafe { SetProcessShutdownParameters(0x1FF, 0) };
}

/// The language that Windows is shown in, or English if the launcher does not have it.
pub fn language() -> Language {
    let mut names = [0u16; 256];
    let (mut count, mut length) = (0, names.len() as u32);
    let names_at = Some(PWSTR(names.as_mut_ptr()));
    let found = unsafe {
        GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut count, names_at, &mut length)
    };
    let first = names.split(|unit| *unit == 0).next().unwrap_or_default();
    match found {
        Ok(()) => Language::from_locale(&String::from_utf16_lossy(first)),
        Err(_) => Language::default(),
    }
}

/// Shows an error to whoever started a program without a console, and waits for the answer.
pub fn show_error(text: &str) {
    let flags = MB_ICONERROR | MB_SETFOREGROUND;
    unsafe { MessageBoxW(None, &HSTRING::from(text), w!("TV Launcher"), flags) };
}

/// Whether there is a copy of the launcher.
pub fn is_running() -> bool {
    let name = w!(r"Local\TvLauncherAgent");
    match unsafe { OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, name) } {
        Ok(mutex) => {
            let _ = unsafe { CloseHandle(mutex) };
            true
        }
        Err(_) => false,
    }
}

/// Opens a program in its own folder, as a double click does. Windows may ask for permission, and
/// this only returns after the answer, so it needs a thread of its own.
pub fn open_program(program: &Path) -> Result<()> {
    let file = HSTRING::from(program);
    let folder = HSTRING::from(program.parent().unwrap_or(Path::new("")));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        // Without windows of errors, as the launcher has its own message.
        fMask: SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
        lpFile: PCWSTR(file.as_ptr()),
        lpDirectory: PCWSTR(folder.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    unsafe {
        // Some extensions of Windows need it. If it fails, most programs still open.
        let ready = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
        let opened = ShellExecuteExW(&mut info);
        if ready.is_ok() {
            CoUninitialize();
        }
        opened
    }
}
#[cfg(test)]
mod tests {
    use windows::Win32::System::WindowsProgramming::QueryUnbiasedInterruptTime;

    use super::*;

    /// The time played is measured with it. On a PC that slept since it started, a clock that
    /// counts the sleep fails here.
    #[test]
    fn the_clock_leaves_out_what_the_pc_slept() {
        let mut awake = 0;
        unsafe { QueryUnbiasedInterruptTime(&mut awake) }.unwrap();
        let awake = Duration::from_nanos(awake * 100);
        assert!(awake_time().abs_diff(awake) < Duration::from_secs(1));
    }
}
