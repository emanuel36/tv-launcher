//! Small questions to Windows.

use std::ffi::c_void;
use std::time::{SystemTime, UNIX_EPOCH};

use tv_core::texts::Language;
use windows::Win32::Foundation::{FILETIME, HWND, SYSTEMTIME};
use windows::Win32::Globalization::{
    GetTimeFormatEx, GetUserPreferredUILanguages, MUI_LANGUAGE_NAME, TIME_NOSECONDS,
};
use windows::Win32::System::Time::{
    FileTimeToSystemTime, SystemTimeToFileTime, SystemTimeToTzSpecificLocalTime,
};
use windows::Win32::UI::WindowsAndMessaging::{
    IsIconic, SW_RESTORE, SetForegroundWindow, ShowWindowAsync,
};
use windows::core::{PCWSTR, PWSTR};

/// Seconds between the start of the clock of Windows, in 1601, and that of Unix.
const WINDOWS_TO_UNIX: u64 = 11_644_473_600;
/// Windows counts time in tenths of a microsecond.
const TICKS: u64 = 10_000_000;
const DAY: u64 = 24 * 60 * 60;

/// The time now, as the user chose to see it in Windows, without seconds.
pub fn clock() -> String {
    let mut text = [0u16; 32];
    let length = unsafe {
        GetTimeFormatEx(
            PCWSTR::null(),
            TIME_NOSECONDS,
            None,
            PCWSTR::null(),
            Some(&mut text),
        )
    };
    // The length counts the zero at the end.
    let length = usize::try_from(length).unwrap_or(0).saturating_sub(1);
    String::from_utf16_lossy(&text[..length])
}

/// How many times midnight passed here since then. Negative for a date in the future.
pub fn days_since(unix: u64) -> i64 {
    let day = |unix| local_day(unix).unwrap_or(0);
    day(unix_now()) - day(unix)
}

pub fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |now| now.as_secs())
}

/// Counts the days up to a moment, in the time of this place.
fn local_day(unix: u64) -> windows::core::Result<i64> {
    let ticks = unix.saturating_add(WINDOWS_TO_UNIX).saturating_mul(TICKS);
    let universal = FILETIME {
        dwLowDateTime: ticks as u32,
        dwHighDateTime: (ticks >> 32) as u32,
    };
    let (mut parts, mut local) = (SYSTEMTIME::default(), SYSTEMTIME::default());
    let mut result = FILETIME::default();
    unsafe {
        FileTimeToSystemTime(&universal, &mut parts)?;
        SystemTimeToTzSpecificLocalTime(None, &parts, &mut local)?;
        SystemTimeToFileTime(&local, &mut result)?;
    }
    let ticks = u64::from(result.dwHighDateTime) << 32 | u64::from(result.dwLowDateTime);
    Ok((ticks / TICKS / DAY) as i64)
}

/// The language that Windows is shown in, or English if the launcher does not have it.
pub fn language() -> Language {
    let mut names = [0u16; 512];
    let (mut count, mut length) = (0, names.len() as u32);
    let result = unsafe {
        let names = Some(PWSTR(names.as_mut_ptr()));
        GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut count, names, &mut length)
    };
    if result.is_err() {
        return Language::default();
    }
    // The names end with a zero each, from the most wanted to the least.
    let first = names.split(|unit| *unit == 0).next().unwrap_or_default();
    Language::from_locale(&String::from_utf16_lossy(first))
}

/// Puts another window in front. Windows only allows it while the interface is in front.
pub fn give_front(window: isize) {
    let window = HWND(window as *mut c_void);
    unsafe {
        // Many games minimize when they lose the front, and it alone does not bring them back.
        if IsIconic(window).as_bool() {
            let _ = ShowWindowAsync(window, SW_RESTORE);
        }
        let _ = SetForegroundWindow(window);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_local_days() {
        let now = unix_now();
        assert_eq!(days_since(now), 0);
        assert_eq!(days_since(now - 24 * 60 * 60), 1);
    }

    #[test]
    fn tells_the_time_without_seconds() {
        assert!((1..=2).contains(&clock().split(':').count()), "{}", clock());
    }
}
