//! Drives, folders and programs, for the user to find a game by hand.

use std::fs;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};

use tv_core::game::{Entry, Kind};
use windows::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_SYSTEM, GetDriveTypeW, GetLogicalDrives,
};
use windows::Win32::System::Diagnostics::Debug::{SEM_FAILCRITICALERRORS, SetThreadErrorMode};
use windows::core::HSTRING;

use crate::folder_games::{is_game_program, is_program};

const DRIVE_REMOVABLE: u32 = 2;
const DRIVE_FIXED: u32 = 3;

/// The drives with this type of Windows.
pub fn drives(is_wanted: impl Fn(u32) -> bool) -> Vec<PathBuf> {
    let bits = unsafe { GetLogicalDrives() };
    ('A'..='Z')
        .enumerate()
        .filter(|(bit, _)| bits & (1 << bit) != 0)
        .map(|(_, letter)| format!(r"{letter}:\"))
        .filter(|drive| is_wanted(unsafe { GetDriveTypeW(&HSTRING::from(drive)) }))
        .map(PathBuf::from)
        .collect()
}

/// What is inside a folder, or the drives without one. Folders come first, each group by name. One
/// that cannot be read is empty.
pub fn list(folder: Option<&Path>) -> Vec<Entry> {
    // Otherwise Windows may ask for the card of an empty reader, in a dialog of its own.
    let _ = unsafe { SetThreadErrorMode(SEM_FAILCRITICALERRORS, None) };
    let Some(folder) = folder else {
        let entry = |drive: PathBuf| Entry {
            name: drive.to_string_lossy().trim_end_matches('\\').to_owned(),
            path: drive,
            kind: Kind::Folder,
        };
        let drives = drives(|kind| kind == DRIVE_FIXED || kind == DRIVE_REMOVABLE);
        return drives.into_iter().map(entry).collect();
    };
    let mut largest = None;
    let mut entries: Vec<Entry> = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let data = entry.metadata().ok()?;
            let hidden = FILE_ATTRIBUTE_HIDDEN.0 | FILE_ATTRIBUTE_SYSTEM.0;
            if data.file_attributes() & hidden != 0 {
                return None;
            }
            let path = entry.path();
            // Not the type of the entry, which for a junction is not a folder.
            let kind = if path.is_dir() {
                Kind::Folder
            } else if !is_program(&path) {
                return None;
            } else if is_uninstaller(&path) {
                Kind::Uninstaller
            } else {
                if is_game_program(&path) {
                    largest = largest.take().max(Some((data.len(), path.clone())));
                }
                Kind::Program
            };
            let name = entry.file_name().to_string_lossy().into_owned();
            Some(Entry { name, path, kind })
        })
        .collect();
    if let Some((_, game)) = largest {
        let game = entries.iter_mut().find(|entry| entry.path == game);
        game.into_iter().for_each(|entry| entry.kind = Kind::Game);
    }
    entries.sort_by_cached_key(|entry| (entry.kind != Kind::Folder, entry.name.to_lowercase()));
    entries
}

fn is_uninstaller(program: &Path) -> bool {
    let name = program.file_stem().unwrap_or_default().to_string_lossy();
    name.to_lowercase().contains("unins")
}
#[cfg(test)]
mod tests {
    use windows::Win32::System::Diagnostics::Debug::GetThreadErrorMode;

    use super::*;

    /// An empty card reader would open a dialog that the controller cannot close.
    #[test]
    fn windows_asks_for_no_disk() {
        list(None);
        assert_ne!(
            unsafe { GetThreadErrorMode() } & SEM_FAILCRITICALERRORS.0,
            0
        );
    }

    #[test]
    fn tells_what_each_thing_is() {
        let root = std::env::temp_dir().join(format!("tv-browse-{}", std::process::id()));
        fs::create_dir_all(root.join("saves")).unwrap();
        let files = [
            ("Game.exe", 20),
            ("PlayGame.exe", 10),
            ("unins000.exe", 90),
            ("setup.exe", 50),
            ("notes.txt", 5),
        ];
        for (name, size) in files {
            fs::write(root.join(name), vec![0; size]).unwrap();
        }
        let entries = list(Some(&root));
        fs::remove_dir_all(&root).unwrap();
        let found: Vec<_> = entries
            .iter()
            .map(|it| (it.name.as_str(), it.kind))
            .collect();
        let expected = [
            ("saves", Kind::Folder),
            ("Game.exe", Kind::Game),
            ("PlayGame.exe", Kind::Program),
            ("setup.exe", Kind::Program),
            ("unins000.exe", Kind::Uninstaller),
        ];
        assert_eq!(found, expected);
    }

    #[test]
    fn an_unreadable_folder_is_empty() {
        assert!(list(Some(Path::new(r"C:\does not exist"))).is_empty());
        assert!(list(None).iter().any(|drive| drive.name == "C:"));
    }
}
