//! Time played that the launcher measured itself.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tv_core::game::{Game, Launch};

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
struct Entry {
    seconds: u64,
    /// End of the last session, in Unix seconds.
    last: u64,
}

/// What is known about each game, by its id.
#[derive(Debug)]
pub struct Played {
    file: PathBuf,
    entries: BTreeMap<String, Entry>,
}

impl Played {
    /// Reads the file, or starts empty if it is missing. A broken one is kept with another name.
    pub fn load(file: &Path) -> Self {
        let entries = fs::read(file).ok().and_then(|text| {
            let entries = serde_json::from_slice(&text).ok();
            if entries.is_none() {
                let _ = fs::rename(file, file.with_extension("broken"));
            }
            entries
        });
        Self {
            file: file.to_owned(),
            entries: entries.unwrap_or_default(),
        }
    }

    /// Adds a session that just ended and saves.
    pub fn add(&mut self, id: &str, seconds: u64, now: u64) -> io::Result<()> {
        let entry = self.entries.entry(id.to_owned()).or_default();
        entry.seconds += seconds;
        entry.last = now;
        // Written to a second file first, so that a crash never leaves half of it.
        let new = self.file.with_extension("new");
        fs::write(&new, serde_json::to_vec(&self.entries)?)?;
        fs::rename(new, &self.file)
    }

    /// Completes the games with what was measured. Steam counts its own hours.
    pub fn apply(&self, games: &mut [Game]) {
        for game in games {
            let Some(entry) = self.entries.get(&game.id) else {
                continue;
            };
            game.last_played = game.last_played.max(Some(entry.last));
            if matches!(game.launch, Launch::Program(_)) {
                game.minutes = u32::try_from(entry.seconds / 60).ok();
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    fn game(launch: Launch, last_played: Option<u64>) -> Game {
        let (id, name) = ("g".into(), "G".into());
        Game {
            id,
            name,
            folder: "C:\\G".into(),
            launch,
            minutes: None,
            last_played,
        }
    }

    #[test]
    fn time_adds_up_and_survives() {
        let file = std::env::temp_dir().join(format!("tv-played-{}.json", std::process::id()));
        let _ = std::fs::remove_file(&file);
        Played::load(&file).add("g", 50, 100).unwrap();
        Played::load(&file).add("g", 80, 200).unwrap();
        let played = Played::load(&file);
        std::fs::write(&file, "{ broken").unwrap();
        let broken = Played::load(&file);
        std::fs::remove_file(file.with_extension("broken")).unwrap();

        let mut games = [game(Launch::Program("g.exe".into()), None)];
        played.apply(&mut games);
        assert_eq!(
            (games[0].minutes, games[0].last_played),
            (Some(2), Some(200))
        );

        let mut games = [game(Launch::Steam(1), Some(300))];
        played.apply(&mut games);
        assert_eq!((games[0].minutes, games[0].last_played), (None, Some(300)));

        broken.apply(&mut games);
        assert_eq!(games[0].last_played, Some(300));
    }

    #[test]
    fn a_broken_file_is_kept_aside() {
        let folder = std::env::temp_dir().join(format!("tv-broken-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join("played.json");
        std::fs::write(&file, "{ broken").unwrap();
        let mut played = Played::load(&file);
        played.add("g", 60, 5).unwrap();
        let aside = std::fs::read_to_string(folder.join("played.broken"));
        std::fs::remove_dir_all(&folder).unwrap();
        assert_eq!(aside.unwrap(), "{ broken");
    }
}
