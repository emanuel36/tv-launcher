//! Finds the processes that belong to a game by the folder they run from.

use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::path::{Path, PathBuf};

use windows::Win32::Foundation::{CloseHandle, ERROR_NO_MORE_FILES, HANDLE};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE,
    QueryFullProcessImageNameW, TerminateProcess,
};
use windows::core::{PWSTR, Result};

/// Longest path Windows can return, in UTF-16 units.
const MAX_LONG_PATH: usize = 32_768;

/// The folder that a link or junction leads to. Windows reports the programs of processes with
/// their real path. A folder that cannot be opened is returned as it is.
pub fn real_path(folder: &Path) -> PathBuf {
    let Ok(real) = std::fs::canonicalize(folder) else {
        return folder.to_owned();
    };
    let text = real.to_string_lossy();
    match (text.strip_prefix(r"\\?\UNC\"), text.strip_prefix(r"\\?\")) {
        (Some(share), _) => PathBuf::from(format!(r"\\{share}")),
        (None, Some(path)) => PathBuf::from(path),
        (None, None) => real,
    }
}

/// Whether `exe` is somewhere inside `folder`, or is `folder` itself, for a game that is a program
/// alone. Ignores case and compares whole names, so `Foo 2` is not inside `Foo`.
pub fn is_inside(folder: &Path, exe: &Path) -> bool {
    let mut parts = exe.components();
    let same = |a: std::path::Component, b: std::path::Component| {
        a.as_os_str().to_string_lossy().to_lowercase()
            == b.as_os_str().to_string_lossy().to_lowercase()
    };
    folder.components().next().is_some()
        && folder
            .components()
            .all(|part| parts.next().is_some_and(|other| same(part, other)))
}

/// The programs of a game: those of its folder, but not the ones of other games there.
#[derive(Clone, Debug)]
pub struct Place {
    folder: PathBuf,
    others: Vec<PathBuf>,
}

impl Place {
    pub fn new(folder: &Path, others: &[PathBuf]) -> Self {
        Self {
            folder: real_path(folder),
            others: others.iter().map(|other| real_path(other)).collect(),
        }
    }

    fn has(&self, exe: &Path) -> bool {
        is_inside(&self.folder, exe) && !self.others.iter().any(|other| is_inside(other, exe))
    }

    /// Ids of the processes of the game, without those that Windows does not let us query.
    pub fn pids(&self) -> Result<Vec<u32>> {
        pids_where(|exe| self.has(exe))
    }
}

/// Ids of the processes whose program is inside `folder`. Processes that Windows does not let us
/// query are left out.
pub fn pids_in_folder(folder: &Path) -> Result<Vec<u32>> {
    pids_where(|exe| is_inside(folder, exe))
}

fn pids_where(is_wanted: impl Fn(&Path) -> bool) -> Result<Vec<u32>> {
    let snapshot = Owned(unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)? });
    let mut entry = PROCESSENTRY32W {
        dwSize: size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    let mut pids = Vec::new();
    let mut next = unsafe { Process32FirstW(snapshot.0, &mut entry) };
    while next.is_ok() {
        let pid = entry.th32ProcessID;
        if program_path(pid).is_some_and(|exe| is_wanted(&exe)) {
            pids.push(pid);
        }
        next = unsafe { Process32NextW(snapshot.0, &mut entry) };
    }
    match next {
        Err(error) if error.code() != ERROR_NO_MORE_FILES.to_hresult() => Err(error),
        _ => Ok(pids),
    }
}

/// Whether a process runs from one of these folders. If Windows does not tell, it may.
pub fn may_be_inside(pid: u32, folders: &[PathBuf]) -> bool {
    pid != 0
        && program_path(pid).is_none_or(|exe| folders.iter().any(|folder| is_inside(folder, &exe)))
}

/// File name of the program of a process, if Windows allows reading it.
pub fn program_name(pid: u32) -> Option<String> {
    let path = program_path(pid)?;
    Some(path.file_name()?.to_string_lossy().into_owned())
}

/// Full path of the program of a process, if Windows allows reading it.
fn program_path(pid: u32) -> Option<PathBuf> {
    let process =
        Owned(unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()? });
    path_of(&process)
}

/// Ends a process of a game. Returns whether Windows allowed it.
pub fn end_if_of(pid: u32, place: &Place) -> bool {
    let access = PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE;
    let Ok(process) = (unsafe { OpenProcess(access, false, pid) }) else {
        return false;
    };
    let process = Owned(process);
    // The id may already belong to another program. While this is open, it cannot change again.
    path_of(&process).is_some_and(|exe| place.has(&exe))
        && unsafe { TerminateProcess(process.0, 1) }.is_ok()
}

fn path_of(process: &Owned) -> Option<PathBuf> {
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
    fn an_empty_folder_contains_nothing() {
        assert!(!is_inside(Path::new(""), Path::new(r"C:\a.exe")));
    }

    #[test]
    fn a_junction_leads_to_the_real_folder() {
        let root = std::env::temp_dir().join(format!("tv-junction-{}", std::process::id()));
        let (target, link) = (root.join("target"), root.join("link"));
        std::fs::create_dir_all(&target).unwrap();
        let made = std::process::Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .args([&link, &target])
            .output()
            .unwrap();
        let (from_link, from_target) = (real_path(&link), real_path(&target));
        std::fs::remove_dir(&link).unwrap();
        std::fs::remove_dir_all(&root).unwrap();
        assert!(made.status.success());
        assert_eq!(from_link, from_target);
        assert!(!from_link.to_string_lossy().starts_with(r"\\?\"));
    }

    #[test]
    fn the_programs_of_others_are_not_of_the_game() {
        let folder = Path::new(r"D:\Retro\Doom");
        let place = Place::new(folder, &[folder.join("editor.exe")]);
        assert!(place.has(&folder.join("doom.exe")));
        // What the program of the game opens.
        assert!(place.has(&folder.join(r"bin\doom-x64.exe")));
        assert!(!place.has(&folder.join("Editor.exe")));
        assert!(!place.has(Path::new(r"D:\Retro\other.exe")));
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
