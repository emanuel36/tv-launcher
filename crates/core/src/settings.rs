//! What the user chose, as it is kept in a file.

use serde::{Deserialize, Serialize};

use crate::displays::Display;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub displays: Vec<Known>,
    /// How long to wait, after a display connects, before opening on it.
    pub delay_seconds: u32,
    pub best_mode: bool,
    pub hdr: bool,
    /// Moves the sound to the TV.
    pub sound: bool,
    /// Minimizes the launcher when the mouse moves.
    pub mouse: bool,
}

/// A display that was connected at least once.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Known {
    pub id: String,
    pub name: String,
    /// Whether the launcher opens by itself on it.
    pub auto: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            displays: Vec::new(),
            delay_seconds: 5,
            best_mode: true,
            hdr: true,
            sound: true,
            mouse: true,
        }
    }
}

impl Settings {
    /// Adds a display that is connected, and returns whether it was new.
    pub fn meet(&mut self, display: &Display) -> bool {
        let is_new = !display.is_virtual && !self.displays.iter().any(|it| it.id == display.id);
        if is_new {
            self.displays.push(Known {
                id: display.id.clone(),
                name: display.name.clone(),
                auto: false,
            });
        }
        is_new
    }

    /// Whether the launcher opens by itself on this display.
    pub fn is_auto(&self, id: &str) -> bool {
        self.displays.iter().any(|it| it.id == id && it.auto)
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
    fn virtual_displays_are_not_known() {
        let mut settings = Settings::default();
        let display = Display {
            is_virtual: true,
            ..tv()
        };
        assert!(!settings.meet(&display));
        assert!(settings.displays.is_empty());
    }

    #[test]
    fn missing_fields_have_defaults() {
        let settings: Settings = serde_json::from_str("{}").unwrap();
        assert_eq!(settings, Settings::default());
        assert_eq!(settings.delay_seconds, 5);
        assert!(settings.best_mode && settings.hdr && settings.sound && settings.mouse);
    }
}
