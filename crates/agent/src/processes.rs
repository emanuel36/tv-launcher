//! Finds the processes that belong to a game by the folder they run from.

use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::path::{Path, PathBuf};

use windows::Win32::Foundation::{CloseHandle, ERROR_NO_MORE_FILES, HANDLE};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::core::{PWSTR, Result};

/// Longest path Windows can return, in UTF-16 units.
const MAX_LONG_PATH: usize = 32_768;

/// Whether `exe` is somewhere inside `folder`. Ignores case and compares whole names, so
/// `Foo 2` is not inside `Foo`.
pub fn is_inside(folder: &Path, exe: &Path) -> bool {
    let mut parts = exe.components();
    let same = |a: std::path::Component, b: std::path::Component| {
        a.as_os_str().to_string_lossy().to_lowercase()
            == b.as_os_str().to_string_lossy().to_lowercase()
    };
    folder
        .components()
        .all(|part| parts.next().is_some_and(|other| same(part, other)))
        && parts.next().is_some()
}

/// Ids of the processes whose program is inside `folder`. Processes that Windows does not let us
/// query are left out.
pub fn pids_in_folder(folder: &Path) -> Result<Vec<u32>> {
    let snapshot = Owned(unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)? });
    let mut entry = PROCESSENTRY32W {
        dwSize: size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    let mut pids = Vec::new();
    let mut next = unsafe { Process32FirstW(snapshot.0, &mut entry) };
    while next.is_ok() {
        let pid = entry.th32ProcessID;
        if program_path(pid).is_some_and(|exe| is_inside(folder, &exe)) {
            pids.push(pid);
        }
        next = unsafe { Process32NextW(snapshot.0, &mut entry) };
    }
    match next {
        Err(error) if error.code() != ERROR_NO_MORE_FILES.to_hresult() => Err(error),
        _ => Ok(pids),
    }
}

/// Full path of the program of a process, if Windows allows reading it.
fn program_path(pid: u32) -> Option<PathBuf> {
    let process =
        Owned(unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()? });
    let mut buffer = vec![0u16; MAX_LONG_PATH];
    let mut length = buffer.len() as u32;
    let name = PWSTR(buffer.as_mut_ptr());
    unsafe { QueryFullProcessImageNameW(process.0, PROCESS_NAME_WIN32, name, &mut length).ok()? };
    Some(OsString::from_wide(&buffer[..length as usize]).into())
}

/// Closes the handle when it goes out of scope.
struct Owned(HANDLE);

impl Drop for Owned {
    fn drop(&mut self) {
        // Nothing useful can be done if closing fails.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn matches_folder_ignoring_case() {
        assert!(is_inside(
            Path::new(r"C:\Games\Foo"),
            Path::new(r"c:\games\FOO\bin\game.exe")
        ));
    }

    #[test]
    fn does_not_match_a_similar_folder() {
        assert!(!is_inside(
            Path::new(r"C:\Games\Foo"),
            Path::new(r"C:\Games\Foo 2\game.exe")
        ));
    }

    #[test]
    fn finds_the_current_process() {
        let exe = std::env::current_exe().unwrap();
        assert!(
            pids_in_folder(exe.parent().unwrap())
                .unwrap()
                .contains(&std::process::id())
        );
    }
}
