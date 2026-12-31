//! Where the state of the controllers comes from.

use std::cell::Cell;
use std::path::PathBuf;

use tv_core::pad_input::Sample;

use crate::xinput::XInput;

pub trait PadSource {
    /// The state of a controller, or `None` if that slot (0 to 3) has none.
    fn sample(&self, slot: u32) -> Option<Sample>;
}

impl PadSource for XInput {
    fn sample(&self, slot: u32) -> Option<Sample> {
        XInput::sample(self, slot)
    }
}

/// A controller that only the launcher sees, for the proofs. A file has its buttons, with the bits
/// of XInput in four hexadecimal digits.
pub struct PadFile {
    path: PathBuf,
    last: Cell<u16>,
}

impl PadFile {
    pub fn new(path: PathBuf) -> Self {
        Self {
            path,
            last: Cell::new(0),
        }
    }
}

impl PadSource for PadFile {
    fn sample(&self, slot: u32) -> Option<Sample> {
        let text = std::fs::read_to_string(&self.path).unwrap_or_default();
        let digits = text.trim();
        // It may be read while it is being written.
        if digits.len() == 4
            && let Ok(buttons) = u16::from_str_radix(digits, 16)
        {
            self.last.set(buttons);
        }
        (slot == 0).then(|| Sample {
            buttons: self.last.get(),
            x: 0,
            y: 0,
        })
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
        std::fs::write(&path, "0000").unwrap();
        assert_eq!(buttons(), 0);
        std::fs::remove_file(&path).unwrap();
        assert_eq!(buttons(), 0);
        assert!(pad.sample(1).is_none());
    }
}
