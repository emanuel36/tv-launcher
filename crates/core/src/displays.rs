//! Displays, and the best way to show the picture on them.

/// A display that is connected and in use.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Display {
    /// The same on every connector and after a restart.
    pub id: String,
    pub name: String,
    /// Its top left corner on the desktop.
    pub position: (i32, i32),
    /// Made by a program, such as those that stream the screen.
    pub is_virtual: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mode {
    pub width: u32,
    pub height: u32,
    pub hz: u32,
}

impl Mode {
    /// Reads one written as `1920x1080@60`.
    pub fn parse(text: &str) -> Option<Self> {
        let (size, hz) = text.split_once('@')?;
        let (width, height) = size.split_once('x')?;
        Some(Self {
            width: width.parse().ok()?,
            height: height.parse().ok()?,
            hz: hz.parse().ok()?,
        })
    }
}

/// The highest rate at the native size, if the display has it.
pub fn best(modes: &[Mode], native: (u32, u32)) -> Option<Mode> {
    modes
        .iter()
        .filter(|mode| (mode.width, mode.height) == native)
        .max_by_key(|mode| mode.hz)
        .copied()
}

/// The model as Windows writes it, such as `GSM0001`, and the name. `maker` and `product` come from
/// `DISPLAYCONFIG_TARGET_DEVICE_NAME`.
pub fn id(maker: u16, product: u16, name: &str) -> String {
    // Three letters of five bits each, with the bytes in the other order.
    let maker = maker.swap_bytes();
    let letter = |shift: u16| char::from(b'@' + (maker >> shift & 31) as u8);
    let model = format!("{}{}{}{product:04X}", letter(10), letter(5), letter(0));
    format!("{model} {name}").trim_end().to_owned()
}
#[cfg(test)]
mod tests {
    use super::*;

    fn mode(width: u32, height: u32, hz: u32) -> Mode {
        Mode { width, height, hz }
    }

    #[test]
    fn picks_the_native_size_and_highest_rate() {
        let modes = [
            mode(4096, 2160, 60),
            mode(3840, 2160, 30),
            mode(3840, 2160, 60),
            mode(3840, 2160, 59),
            mode(1920, 1080, 120),
        ];
        assert_eq!(best(&modes, (3840, 2160)), Some(mode(3840, 2160, 60)));
        assert_eq!(best(&modes, (2560, 1440)), None);
    }

    #[test]
    fn reads_a_mode() {
        assert_eq!(Mode::parse("1920x1080@60"), Some(mode(1920, 1080, 60)));
        for text in ["", "1920x1080", "1920@60", "1920xa@60"] {
            assert_eq!(Mode::parse(text), None);
        }
    }

    #[test]
    fn the_id_is_the_model_and_the_name() {
        // As Windows gives them for a real monitor.
        assert_eq!(id(44048, 41326, "DELL S2421HGF"), "DELA16E DELL S2421HGF");
        assert_eq!(id(44048, 41326, ""), "DELA16E");
    }
}
