//! Finds games without a store, in the folders where people keep them.

use std::collections::HashSet;
use std::fs;
use std::path::{Component, Path, PathBuf};

use tv_core::game::{Game, Launch};
use windows::Win32::Storage::FileSystem::{
    GetDriveTypeW, GetFileVersionInfoSizeW, GetFileVersionInfoW, GetLogicalDrives, VerQueryValueW,
};
use windows::core::HSTRING;

/// Folders at the top of a drive whose subfolders are games.
pub const ROOTS: [&str; 3] = ["Games", "Jogos", "Juegos"];
/// Levels below the folder of the game where its program may be.
const DEPTH: usize = 5;
/// Parts of the names of programs that come with a game but are not the game.
const NOT_A_GAME: [&str; 10] = [
    "setup",
    "install",
    "unins",
    "redist",
    "prereq",
    "crash",
    "report",
    "anticheat",
    "battleye",
    "dxsetup",
];
const DRIVE_FIXED: u32 = 3;

/// A game, and the names it may have in a store, from the best to the worst.
#[derive(Clone, Debug)]
pub struct FolderGame {
    pub game: Game,
    pub names: Vec<String>,
}

/// The folders of games that exist on the fixed drives.
pub fn roots() -> Vec<PathBuf> {
    let drives = unsafe { GetLogicalDrives() };
    ('A'..='Z')
        .enumerate()
        .filter(|(bit, _)| drives & (1 << bit) != 0)
        .map(|(_, letter)| format!(r"{letter}:\"))
        .filter(|drive| unsafe { GetDriveTypeW(&HSTRING::from(drive)) } == DRIVE_FIXED)
        .flat_map(|drive| ROOTS.map(|root| Path::new(&drive).join(root)))
        .filter(|root| root.is_dir())
        .collect()
}

/// The games in these folders, one for each subfolder with a program.
pub fn installed(roots: &[PathBuf]) -> Vec<FolderGame> {
    let mut games: Vec<FolderGame> = roots
        .iter()
        .filter_map(|root| fs::read_dir(root).ok())
        .flat_map(|folders| folders.flatten())
        .map(|folder| folder.path())
        // Not the type of the entry, which for a junction is not a folder.
        .filter(|folder| folder.is_dir() && !folder.join("steamapps").is_dir())
        .filter_map(|folder| game(&folder))
        .collect();
    let mut ids = HashSet::new();
    for FolderGame { game, .. } in &mut games {
        // `Foo 2` and `Foo-2`, or the same name in two places.
        let id = game.id.clone();
        let mut number = 2;
        while !ids.insert(game.id.clone()) {
            game.id = format!("{id}-{number}");
            number += 1;
        }
    }
    games
}

fn game(folder: &Path) -> Option<FolderGame> {
    let (_, program) = largest_program(folder, DEPTH - 1)?;
    let folder_name = folder.file_name()?.to_string_lossy().into_owned();
    let mut names = vec![
        folder_name.clone(),
        program.file_stem()?.to_string_lossy().into_owned(),
    ];
    if let Some(product) = product_name(&program) {
        names.insert(0, product);
    }
    names.dedup();
    let drive = match folder.components().next() {
        Some(Component::Prefix(prefix)) => prefix.as_os_str().to_string_lossy().into_owned(),
        _ => String::new(),
    };
    let game = Game {
        id: format!("pc-{}-{}", id_part(&drive), id_part(&folder_name)),
        name: names[0].clone(),
        folder: folder.to_owned(),
        launch: Launch::Program(program),
        minutes: None,
        last_played: None,
    };
    Some(FolderGame { game, names })
}

/// Letters and digits of any language are safe in a file name, so only the rest is replaced.
fn id_part(text: &str) -> String {
    let text = text.trim_end_matches(':').to_lowercase();
    text.chars()
        .map(|c| if c.is_alphanumeric() { c } else { '-' })
        .collect()
}

fn largest_program(folder: &Path, deeper: usize) -> Option<(u64, PathBuf)> {
    fs::read_dir(folder)
        .ok()?
        .flatten()
        .filter_map(|entry| {
            let (kind, path) = (entry.file_type().ok()?, entry.path());
            if kind.is_dir() {
                return largest_program(&path, deeper.checked_sub(1)?);
            }
            is_game_program(&path).then_some((entry.metadata().ok()?.len(), path))
        })
        .max()
}

/// Whether a program may be a game, by its name.
pub(crate) fn is_game_program(path: &Path) -> bool {
    let name = path.file_stem().unwrap_or_default().to_string_lossy();
    let name = name.to_lowercase();
    is_program(path) && !NOT_A_GAME.iter().any(|part| name.contains(part))
}

pub(crate) fn is_program(path: &Path) -> bool {
    path.extension()
        .is_some_and(|it| it.eq_ignore_ascii_case("exe"))
}

/// The name that the maker wrote in the program.
pub(crate) fn product_name(program: &Path) -> Option<String> {
    let program = HSTRING::from(program);
    let size = unsafe { GetFileVersionInfoSizeW(&program, None) };
    if size == 0 {
        return None;
    }
    // Windows expects the data to be aligned to 4 bytes.
    let mut data = vec![0u32; size.div_ceil(4) as usize];
    unsafe { GetFileVersionInfoW(&program, None, size, data.as_mut_ptr().cast()) }.ok()?;

    let languages = version_value(&data, &HSTRING::from(r"\VarFileInfo\Translation"))?;
    let [language, page] = [languages.first()?, languages.get(1)?];
    let name = format!(r"\StringFileInfo\{language:04x}{page:04x}\ProductName");
    let name = String::from_utf16_lossy(version_value(&data, &HSTRING::from(name))?);
    let name = name.trim_matches(|c: char| c == '\0' || c.is_whitespace());
    (!name.is_empty()).then(|| name.to_owned())
}

/// A value inside the version data of a program, as 16-bit units.
fn version_value<'a>(data: &'a [u32], name: &HSTRING) -> Option<&'a [u16]> {
    let mut value = std::ptr::null_mut();
    let mut length = 0;
    let found =
        unsafe { VerQueryValueW(data.as_ptr().cast(), name, &mut value, &mut length) }.as_bool();
    if !found || value.is_null() {
        return None;
    }
    // The length is in units for texts and in bytes for the list of languages, so it is limited
    // to what is left of the data.
    let start = (value as usize).checked_sub(data.as_ptr() as usize)?;
    let left = size_of_val(data).checked_sub(start)? / 2;
    Some(unsafe { std::slice::from_raw_parts(value.cast(), left.min(length as usize)) })
}
#[cfg(test)]
mod tests {
    use super::*;

    fn games_in(name: &str, files: &[(&str, usize)]) -> Vec<FolderGame> {
        let root = std::env::temp_dir().join(format!("tv-folder-{}-{name}", std::process::id()));
        for (path, size) in files {
            let path = root.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, vec![0; *size]).unwrap();
        }
        let games = installed(std::slice::from_ref(&root));
        std::fs::remove_dir_all(&root).unwrap();
        games
    }

    fn program(game: &FolderGame) -> String {
        let Launch::Program(program) = &game.game.launch else {
            panic!("not a program")
        };
        program.file_name().unwrap().to_string_lossy().into_owned()
    }

    #[test]
    fn the_largest_program_is_the_game() {
        let files = [
            (r"My Game\small.exe", 10),
            (r"My Game\big.exe", 20),
            (r"My Game\setup.exe", 90),
        ];
        let games = games_in("largest", &files);
        assert_eq!(games.len(), 1);
        assert_eq!(program(&games[0]), "big.exe");
        assert!(games[0].game.id.starts_with("pc-") && games[0].game.id.ends_with("-my-game"));
        assert_eq!(games[0].names, ["My Game", "big"]);
        assert_eq!(games[0].game.name, "My Game");
    }

    #[test]
    fn looks_five_levels_down() {
        let games = games_in("deep", &[(r"Deep\a\b\c\d\game.exe", 5)]);
        assert_eq!(program(&games[0]), "game.exe");
        assert!(games_in("deeper", &[(r"Deep\a\b\c\d\e\game.exe", 5)]).is_empty());
    }

    #[test]
    fn folders_without_a_game_are_not_listed() {
        let files = [
            (r"Saves\a.txt", 5),
            (r"SteamLibrary\steamapps\common\x\x.exe", 5),
        ];
        assert!(games_in("none", &files).is_empty());
    }

    #[test]
    fn games_with_similar_folders_have_their_own_ids() {
        let files = [
            (r"Foo 2\a.exe", 5),
            (r"Foo-2\b.exe", 5),
            (r"Foo_2\c.exe", 5),
        ];
        let games = games_in("similar", &files);
        let ids: std::collections::BTreeSet<_> = games.iter().map(|game| &game.game.id).collect();
        assert_eq!(ids.len(), 3, "{ids:?}");
    }

    #[test]
    fn reads_the_product_name() {
        let notepad = Path::new(r"C:\Windows\System32\notepad.exe");
        assert!(product_name(notepad).unwrap().contains("Windows"));
    }
}
