//! Where the state of the controllers comes from.

use std::cell::Cell;
use std::path::PathBuf;

use tv_core::battery::Battery;
use tv_core::pad_input::Sample;
use tv_core::pads::SLOTS;

use crate::playstation::PlayStation;
use crate::xinput::XInput;

pub trait PadSource {
    /// The state of a controller, or `None` if that slot (0 to 3) has none.
    fn sample(&self, slot: u32) -> Option<Sample>;

    fn battery(&self, slot: u32) -> Battery;
}

/// The real controllers. XInput fills the slots from the first one, so those of PlayStation, which
/// it does not know, take them from the last one.
pub struct Controllers {
    xinput: Option<XInput>,
    playstation: PlayStation,
}

impl Controllers {
    pub fn start() -> Self {
        Self {
            xinput: XInput::load().ok(),
            playstation: PlayStation::start(),
        }
    }

    fn playstation(&self, slot: u32) -> Option<Sample> {
        let from_last = (SLOTS - 1).checked_sub(slot as usize)?;
        self.playstation.samples().get(from_last).copied()
    }
}

impl PadSource for Controllers {
    fn sample(&self, slot: u32) -> Option<Sample> {
        let xbox = || self.xinput.as_ref()?.sample(slot);
        self.playstation(slot).or_else(xbox)
    }

    fn battery(&self, slot: u32) -> Battery {
        match (&self.xinput, self.playstation(slot)) {
            (Some(xinput), None) => xinput.battery(slot),
            _ => Battery::Unknown,
        }
    }
}

/// A controller that only the launcher sees, for the proofs. A file has its buttons, with the bits
/// of XInput in four hexadecimal digits, and then the level of its battery, if any.
pub struct PadFile {
    path: PathBuf,
    last: Cell<u16>,
    battery: Cell<Battery>,
}

impl PadFile {
    pub fn new(path: PathBuf) -> Self {
        Self {
            path,
            last: Cell::new(0),
            battery: Cell::default(),
        }
    }
}

impl PadSource for PadFile {
    fn sample(&self, slot: u32) -> Option<Sample> {
        let text = std::fs::read_to_string(&self.path).unwrap_or_default();
        let (digits, battery) = text.trim().split_once(" ").unwrap_or((text.trim(), ""));
        // It may be read while it is being written.
        if digits.len() == 4
            && let Ok(buttons) = u16::from_str_radix(digits, 16)
        {
            self.last.set(buttons);
            let level = battery.parse().map(Battery::Level);
            self.battery.set(level.unwrap_or_default());
        }
        (slot == 0).then(|| Sample {
            buttons: self.last.get(),
            ..Sample::default()
        })
    }

    fn battery(&self, _: u32) -> Battery {
        self.battery.get()
    }
}

#[cfg(test)]
mod tests {
    use tv_core::gesture::GUIDE;

    use super::*;

    #[test]
    fn reads_buttons_from_a_file() {
        let path = std::env::temp_dir().join(format!("tv-pad-{}", std::process::id()));
        let pad = PadFile::new(path.clone());
        let buttons = || pad.sample(0).unwrap().buttons;
        assert_eq!(buttons(), 0);
        std::fs::write(&path, "0400\n").unwrap();
        assert_eq!(buttons(), GUIDE);
        for broken in ["", "00", "zzzz"] {
            std::fs::write(&path, broken).unwrap();
            assert_eq!(buttons(), GUIDE);
        }
        std::fs::write(&path, "0000 2").unwrap();
        assert_eq!(buttons(), 0);
        assert_eq!(pad.battery(0), Battery::Level(2));
        std::fs::remove_file(&path).unwrap();
        assert_eq!(buttons(), 0);
        assert!(pad.sample(1).is_none());
    }
}
