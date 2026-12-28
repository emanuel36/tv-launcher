//! Lists the games installed by Steam, from its files.

use std::cmp::Reverse;
use std::collections::HashSet;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::time::SystemTime;

use crate::game::{Game, Launch};
use crate::settings::Sort;
use crate::vdf::Vdf;

/// "Steamworks Common Redistributables", which is not a game.
const REDISTRIBUTABLES: u32 = 228_980;
/// Bit of `StateFlags` that says a game is installed. It stays while an update waits.
const INSTALLED: u32 = 4;

/// The games that are ready to play. Files that are missing or broken only hide their own games.
/// `steam` is the folder where Steam is.
pub fn installed(steam: &Path) -> Vec<Game> {
    let account = newest_account(steam);
    let mut seen = HashSet::new();
    libraries(steam)
        .iter()
        .flat_map(|library| manifests(library))
        .filter_map(|(library, manifest)| game(&library, &manifest, account.as_ref()))
        .filter(|game| seen.insert(game.id.clone()))
        .collect()
}

/// Puts the last played first, and those never played at the end, by name.
pub fn sort(games: &mut [Game]) {
    games.sort_by_cached_key(|game| order(game, Sort::LastPlayed));
}

/// What to sort by. Those that are equal, or that were never played, go by name.
pub fn order(game: &Game, sort: Sort) -> (Reverse<u64>, String) {
    let first = match sort {
        Sort::LastPlayed => game.last_played.unwrap_or(0),
        Sort::MostPlayed => game.minutes.unwrap_or(0).into(),
        Sort::ByName => 0,
    };
    (Reverse(first), game.name.to_lowercase())
}

fn read(path: &Path) -> Option<Vdf> {
    Vdf::parse(&String::from_utf8_lossy(&fs::read(path).ok()?))
}

fn libraries(steam: &Path) -> Vec<PathBuf> {
    let list = read(&steam.join(r"steamapps\libraryfolders.vdf"));
    let mut libraries = vec![steam.to_owned()];
    if let Some(folders) = list.as_ref().and_then(|list| list.get(&["libraryfolders"])) {
        libraries.extend(
            folders
                .children()
                .filter_map(|(_, folder)| folder.text(&["path"]))
                .map(PathBuf::from),
        );
    }
    libraries
}

/// The manifests of a library, each with the folder of the library.
fn manifests(library: &Path) -> Vec<(PathBuf, Vdf)> {
    let Ok(files) = fs::read_dir(library.join("steamapps")) else {
        return Vec::new();
    };
    files
        .flatten()
        .filter(|file| {
            let name = file.file_name().to_string_lossy().to_lowercase();
            name.starts_with("appmanifest_") && name.ends_with(".acf")
        })
        .filter_map(|file| Some((library.to_owned(), read(&file.path())?)))
        .collect()
}

/// The settings of the account that used Steam last. Only the hours and dates are read from them.
fn newest_account(steam: &Path) -> Option<Vdf> {
    let newest = fs::read_dir(steam.join("userdata"))
        .ok()?
        .flatten()
        .map(|account| account.path().join(r"config\localconfig.vdf"))
        .filter_map(|file| {
            let changed = fs::metadata(&file).and_then(|data| data.modified());
            Some((changed.unwrap_or(SystemTime::UNIX_EPOCH), file)).filter(|(_, f)| f.is_file())
        })
        .max()?;
    read(&newest.1)
}

fn game(library: &Path, manifest: &Vdf, account: Option<&Vdf>) -> Option<Game> {
    let field = |name| manifest.text(&["AppState", name]);
    let id: u32 = field("appid")?.parse().ok()?;
    let flags: u32 = field("StateFlags")?.parse().ok()?;
    if id == REDISTRIBUTABLES || flags & INSTALLED == 0 {
        return None;
    }
    let folder = field("installdir")?;
    // Force close ends what is in the folder, so it must belong to this game alone.
    let mut parts = Path::new(folder).components();
    let (Some(Component::Normal(_)), None) = (parts.next(), parts.next()) else {
        return None;
    };
    let played = account.and_then(|account| {
        let id = id.to_string();
        account.get(&[
            "UserLocalConfigStore",
            "Software",
            "Valve",
            "Steam",
            "apps",
            &id,
        ])
    });
    let number = |text: Option<&str>| text?.parse::<u64>().ok().filter(|number| *number > 0);
    let own = |name| number(played.and_then(|played| played.text(&[name])));
    Some(Game {
        id: format!("steam-{id}"),
        name: field("name")?.to_owned(),
        folder: library.join(r"steamapps\common").join(folder),
        launch: Launch::Steam(id),
        minutes: own("Playtime").and_then(|minutes| minutes.try_into().ok()),
        // The file of the account can be days late.
        last_played: number(field("LastPlayed")).max(own("LastPlayed")),
    })
}
#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    /// A Steam folder with one library, removed at the end.
    struct Steam(PathBuf);

    impl Steam {
        fn new(name: &str) -> Self {
            let root = std::env::temp_dir().join(format!("tv-steam-{}-{name}", std::process::id()));
            std::fs::create_dir_all(root.join("steamapps")).unwrap();
            let steam = Self(root);
            steam.libraries(&[]);
            steam
        }

        fn libraries(&self, others: &[&str]) {
            let own = self.0.to_string_lossy().into_owned();
            let entries: String = [own.as_str()]
                .iter()
                .chain(others)
                .enumerate()
                .map(|(n, path)| {
                    format!(
                        "\"{n}\" {{ \"path\" \"{}\" }}\n",
                        path.replace('\\', "\\\\")
                    )
                })
                .collect();
            self.write(
                r"steamapps\libraryfolders.vdf",
                &format!("\"libraryfolders\" {{ {entries} }}"),
            );
        }

        fn write(&self, path: &str, text: &str) {
            let path = self.0.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }

        fn game(&self, id: u32, flags: u32, last_played: u64) {
            self.write(
                &format!(r"steamapps\appmanifest_{id}.acf"),
                &format!(
                    "\"AppState\" {{ \"appid\" \"{id}\" \"name\" \"Game {id}\" \"StateFlags\" \
                     \"{flags}\" \"installdir\" \"Folder {id}\" \"LastPlayed\" \"{last_played}\" }}"
                ),
            );
        }

        fn ids(&self) -> Vec<String> {
            let mut ids: Vec<_> = installed(&self.0).into_iter().map(|game| game.id).collect();
            ids.sort();
            ids
        }
    }

    impl Drop for Steam {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// Force close ends everything in the folder of a game, so it can never be the one of them all.
    #[test]
    fn a_game_without_a_folder_of_its_own_is_left_out() {
        let steam = Steam::new("folder");
        steam.game(10, 4, 0);
        for (id, folder) in [
            (20, ""),
            (30, "."),
            (40, r"..\\.."),
            (50, r"C:\\"),
            (60, "/"),
        ] {
            steam.write(
                &format!(r"steamapps\appmanifest_{id}.acf"),
                &format!(
                    "\"AppState\" {{ \"appid\" \"{id}\" \"name\" \"Game\" \"StateFlags\" \"4\" \
                     \"installdir\" \"{folder}\" }}"
                ),
            );
        }
        assert_eq!(steam.ids(), ["steam-10"]);
    }

    #[test]
    fn lists_ready_games_once() {
        let steam = Steam::new("once");
        steam.game(10, 4, 0);
        let own = steam.0.to_string_lossy().into_owned();
        steam.libraries(&[&own]);
        let games = installed(&steam.0);
        assert_eq!(
            games,
            [Game {
                id: "steam-10".into(),
                name: "Game 10".into(),
                folder: steam.0.join(r"steamapps\common\Folder 10"),
                launch: Launch::Steam(10),
                minutes: None,
                last_played: None,
            }]
        );
    }

    #[test]
    fn skips_redistributables_and_unfinished_installs() {
        let steam = Steam::new("unfinished");
        for (id, flags) in [(10, 4), (20, 6), (30, 1026), (228980, 4)] {
            steam.game(id, flags, 0);
        }
        assert_eq!(steam.ids(), ["steam-10", "steam-20"]);
    }

    #[test]
    fn a_broken_manifest_hides_only_itself() {
        let steam = Steam::new("broken");
        steam.game(10, 4, 0);
        steam.write(
            r"steamapps\appmanifest_20.acf",
            "\"AppState\" { \"appid\" \"2",
        );
        assert_eq!(steam.ids(), ["steam-10"]);
    }

    #[test]
    fn a_missing_drive_hides_only_its_games() {
        let steam = Steam::new("drive");
        steam.game(10, 4, 0);
        steam.libraries(&[r"C:\does not exist\library"]);
        assert_eq!(steam.ids(), ["steam-10"]);
    }

    #[test]
    fn uses_the_newest_date() {
        let steam = Steam::new("date");
        steam.game(10, 4, 500);
        steam.game(20, 4, 100);
        steam.write(
            r"userdata\1\config\localconfig.vdf",
            "\"UserLocalConfigStore\" { \"Software\" { \"Valve\" { \"steam\" { \"Apps\" { \
             \"10\" { \"LastPlayed\" \"300\" \"Playtime\" \"90\" } \
             \"20\" { \"LastPlayed\" \"400\" } } } } } }",
        );
        let mut games = installed(&steam.0);
        sort(&mut games);
        let seen: Vec<_> = games.iter().map(|g| (g.last_played, g.minutes)).collect();
        assert_eq!(seen, [(Some(500), Some(90)), (Some(400), None)]);
    }

    #[test]
    fn works_without_an_account_file() {
        let steam = Steam::new("account");
        steam.game(10, 4, 500);
        assert_eq!(installed(&steam.0)[0].last_played, Some(500));
    }

    #[test]
    fn never_played_games_come_last_by_name() {
        let steam = Steam::new("sort");
        for (id, date) in [(30, 0), (10, 5), (20, 0), (40, 9)] {
            steam.game(id, 4, date);
        }
        let mut games = installed(&steam.0);
        sort(&mut games);
        let ids: Vec<_> = games.iter().map(|game| game.id.as_str()).collect();
        assert_eq!(ids, ["steam-40", "steam-10", "steam-20", "steam-30"]);
    }
}
