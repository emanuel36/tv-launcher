//! What is known about a controller, without making up what is not.

use serde::{Deserialize, Serialize};

use crate::settings::Warning;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Battery {
    #[default]
    Unknown,
    /// From 0, almost empty, to 3.
    Level(u8),
}

impl Battery {
    /// Takes the type and the level that XInput gives. What it calls wired and full is also what
    /// it says of controllers that tell nothing.
    pub fn from_xinput(kind: u8, level: u8) -> Self {
        const ALKALINE: u8 = 2;
        const NIMH: u8 = 3;
        match kind {
            ALKALINE | NIMH if level <= 3 => Self::Level(level),
            _ => Self::Unknown,
        }
    }

    pub fn is_low(self) -> bool {
        self == Self::Level(0)
    }

    /// What to believe after `before`, the reading that came right before this one. A controller
    /// that just connected may look almost empty for a moment.
    pub fn after(self, before: Self) -> Self {
        if self.is_low() { before } else { self }
    }
}

/// A connected controller, as the interface shows it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pad {
    pub battery: Battery,
    /// How far each stick is from the center when nobody touches it, in %.
    pub drift: Option<[u8; 2]>,
    /// Since it connected.
    pub minutes: u32,
    /// The last one that was used.
    pub is_last: bool,
}

/// Whether to tell the user to charge the controller in use. One that only gives a level counts as
/// low at the last one, whatever the percentage chosen.
pub fn warns(pads: &[Pad], warning: Warning) -> bool {
    let last = pads.iter().find(|pad| pad.is_last).or(pads.first());
    warning != Warning::Never && last.is_some_and(|pad| pad.battery.is_low())
}
#[cfg(test)]
mod tests {
    use super::*;

    fn pad(level: u8, is_last: bool) -> Pad {
        Pad {
            battery: Battery::Level(level),
            is_last,
            ..Pad::default()
        }
    }

    #[test]
    fn a_wired_controller_has_no_battery() {
        assert_eq!(Battery::from_xinput(1, 3), Battery::Unknown);
        assert_eq!(Battery::from_xinput(255, 0), Battery::Unknown);
        assert_eq!(Battery::from_xinput(2, 1), Battery::Level(1));
        assert!(!Battery::Unknown.is_low());
    }

    #[test]
    fn almost_empty_counts_when_it_is_read_twice() {
        use Battery::{Level, Unknown};
        assert_eq!(Level(0).after(Unknown), Unknown);
        assert_eq!(Level(0).after(Level(1)), Level(1));
        assert_eq!(Level(0).after(Level(0)), Level(0));
        assert_eq!(Level(2).after(Unknown), Level(2));
        assert_eq!(Unknown.after(Level(0)), Unknown);
    }

    #[test]
    fn warns_only_about_the_one_in_use_on_the_last_level() {
        assert!(warns(&[pad(0, true)], Warning::At20));
        assert!(warns(&[pad(0, true)], Warning::At10));
        assert!(!warns(&[pad(0, true)], Warning::Never));
        assert!(!warns(&[pad(1, true)], Warning::At20));
        assert!(!warns(&[pad(0, false), pad(3, true)], Warning::At20));
        assert!(!warns(&[], Warning::At20));
    }
}
