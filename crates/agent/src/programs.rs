//! Finds the programs of this PC: those of the Start menu, and the installed ones that have no
//! shortcut there.

use std::collections::HashSet;
use std::fs;
use std::path::{Component, Path, PathBuf};

use tv_core::game::{Game, Launch};
use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    CoTaskMemFree, IPersistFile, STGM_READ,
};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, REG_VALUE_TYPE, RRF_RT_REG_DWORD,
    RRF_RT_REG_SZ, RegCloseKey, RegEnumKeyExW, RegGetValueW, RegOpenKeyExW,
};
use windows::Win32::UI::Shell::{
    FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_Downloads, FOLDERID_Music, FOLDERID_Pictures,
    FOLDERID_PublicDesktop, FOLDERID_PublicDocuments, FOLDERID_PublicDownloads,
    FOLDERID_SavedGames, FOLDERID_Videos, IShellLinkW, KF_FLAG_DONT_VERIFY, SHGetKnownFolderPath,
    ShellLink,
};
use windows::core::{HSTRING, Interface, PWSTR, Result};

use crate::folder_games::{FolderGame, ROOTS, is_game_program, is_program, product_name};
use crate::startup::PROGRAM;

/// Levels of folders of the Start menu that are read.
const MENU_DEPTH: usize = 4;
const UNINSTALL: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";
const UNINSTALL_32: &str = r"Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall";

/// Parts of names that are not of something to open from the couch.
const TOOLS: [&str; 14] = [
    "uninst",
    "desinst",
    "remove",
    "setup",
    "help",
    "ajuda",
    "manual",
    "readme",
    "website",
    "config",
    "update",
    "repair",
    "diagnos",
    "command prompt",
];

/// The programs of the PC, without those of Windows, tools or Steam. Takes up to some seconds.
/// With `menu`, only those with a shortcut in that folder.
pub fn found(menu: Option<&Path>) -> Vec<FolderGame> {
    let mut seen = HashSet::new();
    let mut is_new = |program: &Path| seen.insert(program.to_string_lossy().to_lowercase());
    let mut games: Vec<FolderGame> = shortcuts(menu)
        .into_iter()
        .filter(|(name, program)| is_wanted(name, program) && is_new(program))
        .filter_map(|(name, program)| game(&program, Some(name)))
        .collect();
    let with_shortcut: Vec<PathBuf> = games.iter().map(|it| it.game.folder.clone()).collect();
    let installed = match menu {
        Some(_) => Vec::new(),
        None => installed(),
    };
    let installed = installed
        .into_iter()
        .filter(|(name, program)| is_wanted(name, program) && is_new(program))
        .filter(|(_, program)| {
            !with_shortcut
                .iter()
                .any(|folder| program.starts_with(folder))
        })
        .filter_map(|(name, program)| game(&program, Some(name)));
    games.extend(installed);
    games
}

/// A program that the user chose. `name` is that of its shortcut, if it has one.
pub fn game(program: &Path, name: Option<String>) -> Option<FolderGame> {
    let stem = program.file_stem()?.to_string_lossy().into_owned();
    let parent = program.parent()?;
    let is_alone = !is_shared(parent);
    let folder_name = parent
        .file_name()
        .filter(|_| is_alone)
        .map(|it| it.to_string_lossy().into_owned());
    let names = [name, product_name(program), folder_name, Some(stem.clone())];
    let mut names: Vec<String> = names.into_iter().flatten().collect();
    names.dedup();
    let game = Game {
        id: id(&stem, program),
        name: names.first()?.clone(),
        // What is in it can be closed by force, so it must belong to this program alone.
        folder: if is_alone { parent } else { program }.to_owned(),
        launch: Launch::Program(program.to_owned()),
        minutes: None,
        last_played: None,
    };
    Some(FolderGame { game, names })
}

/// The same on every start, and different for programs with the same name.
fn id(stem: &str, program: &Path) -> String {
    let stem: String = stem
        .to_lowercase()
        .chars()
        .take(40)
        .map(|c| if c.is_alphanumeric() { c } else { '-' })
        .collect();
    let path = program.to_string_lossy().to_lowercase();
    // FNV-1a, as the hashes of the standard library may change.
    let hash = path.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    });
    format!("app-{stem}-{hash:016x}")
}

/// The folders of Windows where people put anything, wherever they were moved to.
fn known_folders() -> Vec<PathBuf> {
    let ids = [
        FOLDERID_Desktop,
        FOLDERID_Documents,
        FOLDERID_Downloads,
        FOLDERID_Music,
        FOLDERID_Pictures,
        FOLDERID_PublicDesktop,
        FOLDERID_PublicDocuments,
        FOLDERID_PublicDownloads,
        FOLDERID_SavedGames,
        FOLDERID_Videos,
    ];
    let path = |id| unsafe {
        let text = SHGetKnownFolderPath(&id, KF_FLAG_DONT_VERIFY, None).ok()?;
        let path = text.to_string().ok();
        CoTaskMemFree(Some(text.as_ptr().cast()));
        path.map(PathBuf::from)
    };
    ids.into_iter().filter_map(path).collect()
}

/// Whether there is a program in a folder of this one, down to some levels.
fn has_programs_below(folder: &Path, levels: usize) -> bool {
    let folders = fs::read_dir(folder).into_iter().flatten().flatten();
    let mut folders = folders.map(|it| it.path()).filter(|it| it.is_dir());
    let has_one = |folder: &Path| {
        let mut files = fs::read_dir(folder).into_iter().flatten().flatten();
        files.any(|it| is_game_program(&it.path()))
    };
    levels > 0 && folders.any(|it| has_one(&it) || has_programs_below(&it, levels - 1))
}

/// Whether programs that have nothing to do with each other live in this folder.
fn is_shared(folder: &Path) -> bool {
    let normal = folder
        .components()
        .filter(|it| matches!(it, Component::Normal(_)));
    let depth = normal.count();
    let name = folder.file_name().unwrap_or_default().to_string_lossy();
    // At the top of a drive, only one without other programs below may be of a single one.
    let is_shared_top = || {
        ROOTS.iter().any(|root| root.eq_ignore_ascii_case(&name)) || has_programs_below(folder, 2)
    };
    if depth == 0 || (depth == 1 && is_shared_top()) {
        return true;
    }
    let variable = |name| std::env::var_os(name).map(PathBuf::from);
    let same = |a: &Path, b: &Path| {
        a.to_string_lossy()
            .eq_ignore_ascii_case(&b.to_string_lossy())
    };
    let exact = [
        "ProgramFiles",
        "ProgramFiles(x86)",
        "ProgramW6432",
        "ProgramData",
        "APPDATA",
        "LOCALAPPDATA",
        "USERPROFILE",
        "PUBLIC",
        "TEMP",
    ];
    let exact = exact.into_iter().filter_map(variable);
    if exact.chain(known_folders()).any(|it| same(&it, folder)) {
        return true;
    }
    // Any other folder where people put things.
    let profiles = ["USERPROFILE", "PUBLIC", "OneDrive", "OneDriveCommercial"];
    let is_of_profile =
        |profile: PathBuf| folder.parent().is_some_and(|parent| same(parent, &profile));
    let programs = variable("LOCALAPPDATA").map(|it| it.join("Programs"));
    is_of_windows(folder)
        || profiles.into_iter().filter_map(variable).any(is_of_profile)
        || programs.is_some_and(|it| same(&it, folder))
}

fn is_of_windows(path: &Path) -> bool {
    let windows = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    let (path, windows) = (
        path.to_string_lossy().to_lowercase(),
        windows.to_lowercase(),
    );
    path == windows || path.starts_with(&format!(r"{windows}\"))
}

fn is_wanted(name: &str, program: &Path) -> bool {
    let name = name.to_lowercase();
    let file = program
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase();
    let path = program.to_string_lossy().to_lowercase();
    is_game_program(program)
        && !is_of_windows(program)
        && !path.contains(r"\steamapps\")
        && !path.contains(r"\windowsapps\")
        && !["steam.exe", "tv-agent.exe", "tv-ui.exe", PROGRAM].contains(&file.as_str())
        && !TOOLS
            .iter()
            .any(|tool| name.contains(tool) || file.contains(tool))
        && program.is_file()
}

/// Name and program of the shortcuts of the Start menu, without those that open something with it.
fn shortcuts(menu: Option<&Path>) -> Vec<(String, PathBuf)> {
    // It fails if the thread already has COM of another kind, which also works.
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    let mut files = Vec::new();
    let of_windows = ["ProgramData", "APPDATA"].into_iter().filter_map(|base| {
        let base = std::env::var_os(base)?;
        Some(Path::new(&base).join(r"Microsoft\Windows\Start Menu"))
    });
    let menus: Vec<PathBuf> = match menu {
        Some(menu) => vec![menu.to_owned()],
        None => of_windows.collect(),
    };
    for menu in menus {
        links(&menu, MENU_DEPTH, &mut files);
    }
    let read = |file: PathBuf| {
        let name = file.file_stem()?.to_string_lossy().into_owned();
        let (program, arguments) = target(&file).ok()?;
        arguments.is_empty().then_some((name, program))
    };
    files.into_iter().filter_map(read).collect()
}

fn links(folder: &Path, deeper: usize, files: &mut Vec<PathBuf>) {
    for path in fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = path.path();
        if path.is_dir() {
            if let Some(deeper) = deeper.checked_sub(1) {
                links(&path, deeper, files);
            }
        } else if path
            .extension()
            .is_some_and(|it| it.eq_ignore_ascii_case("lnk"))
        {
            files.push(path);
        }
    }
}

/// The program and the arguments of a shortcut.
pub(crate) fn target(file: &Path) -> Result<(PathBuf, String)> {
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.cast::<IPersistFile>()?
            .Load(&HSTRING::from(file), STGM_READ)?;
        let mut path = [0u16; 1024];
        link.GetPath(&mut path, std::ptr::null_mut(), 0)?;
        let mut arguments = [0u16; 1024];
        link.GetArguments(&mut arguments)?;
        Ok((
            PathBuf::from(text(&path)),
            text(&arguments).trim().to_owned(),
        ))
    }
}

fn text(buffer: &[u16]) -> String {
    let end = buffer
        .iter()
        .position(|unit| *unit == 0)
        .unwrap_or(buffer.len());
    String::from_utf16_lossy(&buffer[..end])
}

/// Name and program of what is in the list of installed programs of Windows.
fn installed() -> Vec<(String, PathBuf)> {
    let places = [
        (HKEY_LOCAL_MACHINE, UNINSTALL),
        (HKEY_LOCAL_MACHINE, UNINSTALL_32),
        (HKEY_CURRENT_USER, UNINSTALL),
    ];
    let mut found = Vec::new();
    for (root, place) in places {
        for key in subkeys(root, place) {
            let key = format!(r"{place}\{key}");
            if registry_number(root, &key, "SystemComponent") == Some(1) {
                continue;
            }
            let Some(name) = registry_text(root, &key, "DisplayName") else {
                continue;
            };
            // Such as `"C:\Game\game.exe",0`.
            let icon = registry_text(root, &key, "DisplayIcon").unwrap_or_default();
            let icon = icon
                .rsplit_once(',')
                .map_or(icon.as_str(), |(file, _)| file);
            let program = PathBuf::from(icon.trim_matches('"'));
            if is_program(&program) {
                found.push((name, program));
            }
        }
    }
    found
}

fn subkeys(root: HKEY, path: &str) -> Vec<String> {
    let mut key = HKEY::default();
    if unsafe { RegOpenKeyExW(root, &HSTRING::from(path), None, KEY_READ, &mut key) }
        != ERROR_SUCCESS
    {
        return Vec::new();
    }
    let mut names = Vec::new();
    loop {
        // Windows does not allow longer names.
        let mut name = [0u16; 256];
        let mut length = name.len() as u32;
        let buffer = Some(PWSTR(name.as_mut_ptr()));
        let index = names.len() as u32;
        let result =
            unsafe { RegEnumKeyExW(key, index, buffer, &mut length, None, None, None, None) };
        if result != ERROR_SUCCESS {
            break;
        }
        names.push(String::from_utf16_lossy(&name[..length as usize]));
    }
    let _ = unsafe { RegCloseKey(key) };
    names
}

fn registry_text(root: HKEY, key: &str, name: &str) -> Option<String> {
    let mut buffer = [0u16; 1024];
    let mut bytes = size_of_val(&buffer) as u32;
    let result = unsafe {
        RegGetValueW(
            root,
            &HSTRING::from(key),
            &HSTRING::from(name),
            RRF_RT_REG_SZ,
            None,
            Some(buffer.as_mut_ptr().cast()),
            Some(&mut bytes),
        )
    };
    let text = text(&buffer);
    (result == ERROR_SUCCESS && !text.is_empty()).then_some(text)
}

fn registry_number(root: HKEY, key: &str, name: &str) -> Option<u32> {
    let mut number = 0u32;
    let mut bytes = size_of::<u32>() as u32;
    let mut kind = REG_VALUE_TYPE::default();
    let result = unsafe {
        RegGetValueW(
            root,
            &HSTRING::from(key),
            &HSTRING::from(name),
            RRF_RT_REG_DWORD,
            Some(&mut kind),
            Some((&raw mut number).cast()),
            Some(&mut bytes),
        )
    };
    (result == ERROR_SUCCESS).then_some(number)
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_in_a_shared_folder_is_followed_alone() {
        let profile = PathBuf::from(std::env::var_os("USERPROFILE").unwrap());
        let shared = [
            PathBuf::from(r"D:\game.exe"),
            PathBuf::from(r"D:\Games\game.exe"),
            profile.join(r"Downloads\game.exe"),
            PathBuf::from(std::env::var_os("ProgramFiles").unwrap()).join("game.exe"),
        ];
        for program in shared {
            assert_eq!(game(&program, None).unwrap().game.folder, program);
        }
        if let Some(cloud) = std::env::var_os("OneDrive") {
            let program = Path::new(&cloud).join(r"Any folder\game.exe");
            assert_eq!(game(&program, None).unwrap().game.folder, program);
        }
        let own = Path::new(r"D:\Games\Doom\doom.exe");
        let found = game(own, None).unwrap();
        assert_eq!(found.game.folder, Path::new(r"D:\Games\Doom"));
        assert_eq!(found.names, ["Doom", "doom"]);
    }

    #[test]
    fn knows_the_folders_that_people_can_move() {
        let known = known_folders();
        assert!(known.len() >= 5);
        assert!(known.iter().all(|it| is_shared(it)));
    }

    #[test]
    fn sees_programs_in_the_folders_below() {
        let root = std::env::temp_dir().join(format!("tv-below-{}", std::process::id()));
        fs::create_dir_all(root.join(r"tool\bin")).unwrap();
        fs::write(root.join("game.exe"), "").unwrap();
        let alone = has_programs_below(&root, 2);
        fs::write(root.join(r"tool\bin\tool.exe"), "").unwrap();
        let (near, far) = (has_programs_below(&root, 1), has_programs_below(&root, 2));
        fs::remove_dir_all(&root).unwrap();
        assert_eq!([alone, near, far], [false, false, true]);
    }

    #[test]
    fn programs_with_the_same_name_have_their_own_ids() {
        let id_of = |path: &str| game(Path::new(path), None).unwrap().game.id;
        assert_ne!(id_of(r"D:\a\game.exe"), id_of(r"D:\b\game.exe"));
        assert_eq!(id_of(r"D:\a\game.exe"), id_of(r"d:\A\GAME.exe"));
        assert!(id_of(r"D:\a\My Game!.exe").starts_with("app-my-game--"));
    }

    #[test]
    fn tools_are_not_listed() {
        let notepad = Path::new(r"C:\Windows\System32\notepad.exe");
        assert!(!is_wanted("Notepad", notepad));
        // This test is a program that exists and is not of Windows.
        let own = std::env::current_exe().unwrap();
        assert!(is_wanted("Doom", &own));
        assert!(!is_wanted("Uninstall Doom", &own));
        assert!(!is_wanted("Doom Help", &own));
        assert!(!is_wanted("Doom", Path::new(r"D:\missing\doom.exe")));
        // The shortcut that installing the launcher creates.
        let root = std::env::temp_dir().join(format!("tv-own-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        let launcher = root.join("tv-launcher.exe");
        fs::write(&launcher, "").unwrap();
        let is_listed = is_wanted("TV Launcher", &launcher);
        fs::remove_dir_all(&root).unwrap();
        assert!(!is_listed);
    }

    #[test]
    fn a_shortcut_leads_to_its_program() {
        let file = std::env::temp_dir().join(format!("tv-link-{}.lnk", std::process::id()));
        let program = std::env::current_exe().unwrap();
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let link: IShellLinkW =
                CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).unwrap();
            link.SetPath(&HSTRING::from(program.as_path())).unwrap();
            link.SetArguments(windows::core::w!("--fast")).unwrap();
            let link: IPersistFile = link.cast().unwrap();
            link.Save(&HSTRING::from(file.as_path()), true).unwrap();
        }
        let found = target(&file).unwrap();
        fs::remove_file(&file).unwrap();
        assert_eq!(found, (program, "--fast".to_owned()));
    }
}
