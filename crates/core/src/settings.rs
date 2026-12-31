//! What the user chose, as it is kept in a file.

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::displays::{Display, Picture};
use crate::texts::Language;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Sort {
    #[default]
    LastPlayed,
    ByName,
    MostPlayed,
}

/// The buttons drawn in the hints.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Icons {
    #[default]
    Automatic,
    Xbox,
    PlayStation,
}

/// When to say that the battery is low.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Warning {
    #[default]
    At20,
    At10,
    Never,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub displays: Vec<Known>,
    /// How long to wait, after a display connects, before opening on it.
    pub delay_seconds: u32,
    /// Moves the sound to the TV.
    pub sound: bool,
    /// Starts with Windows. Only Windows keeps it, so the one in the file means nothing.
    pub startup: bool,
    /// Minimizes the launcher when the mouse moves.
    pub mouse: bool,
    /// Shows the games of Steam.
    pub steam: bool,
    pub sort: Sort,
    pub icons: Icons,
    pub battery_warning: Warning,
    /// `None` follows Windows.
    pub language: Option<Language>,
    /// Without animations.
    pub reduced: bool,
    pub large_text: bool,
    pub sounds: bool,
    /// The user already went through the first use.
    pub is_set_up: bool,
    /// The games that were turned on or off by hand, by their ids.
    pub chosen: BTreeMap<String, bool>,
    /// Programs that the user added.
    pub added: Vec<PathBuf>,
}

/// A display that was connected at least once.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Known {
    pub id: String,
    pub name: String,
    /// Whether the launcher opens by itself on it.
    #[serde(default)]
    pub auto: bool,
    /// While the launcher is on it.
    #[serde(default)]
    pub picture: Picture,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            displays: Vec::new(),
            delay_seconds: 5,
            sound: true,
            startup: false,
            mouse: true,
            steam: true,
            sort: Sort::default(),
            icons: Icons::default(),
            battery_warning: Warning::default(),
            language: None,
            reduced: false,
            large_text: false,
            sounds: false,
            is_set_up: false,
            chosen: BTreeMap::new(),
            added: Vec::new(),
        }
    }
}

impl Settings {
    /// Adds a display that is connected, and returns whether it was new.
    pub fn meet(&mut self, display: &Display) -> bool {
        let is_new = !self.displays.iter().any(|it| it.id == display.id);
        if is_new {
            self.displays.push(Known {
                id: display.id.clone(),
                name: display.name.clone(),
                auto: false,
                picture: Picture::default(),
            });
        }
        is_new
    }

    /// Whether the launcher shows a game. Those of Steam start on, and the others off.
    pub fn shows(&self, id: &str, from_steam: bool) -> bool {
        (self.steam || !from_steam) && self.chosen.get(id).copied().unwrap_or(from_steam)
    }

    /// Whether the launcher opens by itself on this display.
    pub fn is_auto(&self, id: &str) -> bool {
        self.displays.iter().any(|it| it.id == id && it.auto)
    }

    /// The picture that the user wants on this display.
    pub fn picture(&self, id: &str) -> Picture {
        let known = self.displays.iter().find(|it| it.id == id);
        known.map(|it| it.picture).unwrap_or_default()
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    fn tv() -> Display {
        Display {
            id: "GSM0001 LG TV SSCR2".into(),
            name: "LG TV SSCR2".into(),
            ..Display::default()
        }
    }

    #[test]
    fn new_displays_start_off() {
        let mut settings = Settings::default();
        assert!(settings.meet(&tv()));
        assert!(!settings.is_auto(&tv().id));
        settings.displays[0].auto = true;
        // Seeing it again changes nothing.
        assert!(!settings.meet(&tv()));
        assert!(settings.is_auto(&tv().id));
        assert_eq!(settings.displays.len(), 1);
    }

    #[test]
    fn virtual_displays_start_off_too() {
        let mut settings = Settings::default();
        let display = Display {
            is_virtual: true,
            ..tv()
        };
        assert!(settings.meet(&display));
        assert!(!settings.is_auto(&display.id));
    }

    #[test]
    fn only_steam_games_start_on() {
        let mut settings = Settings::default();
        assert!(settings.shows("steam-1", true));
        assert!(!settings.shows("pc-1", false));
        settings.chosen.insert("steam-1".into(), false);
        settings.chosen.insert("pc-1".into(), true);
        assert!(!settings.shows("steam-1", true));
        assert!(settings.shows("pc-1", false));
        // Without Steam, the choices are kept for later.
        settings.steam = false;
        assert!(!settings.shows("steam-2", true));
        assert!(settings.shows("pc-1", false));
        assert_eq!(settings.chosen.len(), 2);
    }

    #[test]
    fn missing_fields_have_defaults() {
        let settings: Settings = serde_json::from_str("{}").unwrap();
        assert_eq!(settings, Settings::default());
        assert_eq!(settings.delay_seconds, 5);
        assert!(settings.sound && settings.mouse);
    }

    #[test]
    fn a_file_from_before_the_pictures_is_read() {
        let old = r#"{"best_mode":true,"hdr":true,"displays":[{"id":"a","name":"A","auto":true}]}"#;
        let settings: Settings = serde_json::from_str(old).unwrap();
        assert!(settings.is_auto("a"));
        assert_eq!(settings.picture("a"), Picture::default());
        assert_eq!(settings.picture("other"), Picture::default());
    }
}
