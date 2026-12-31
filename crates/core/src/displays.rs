//! Displays, and the best way to show the picture on them.

use serde::{Deserialize, Serialize};

/// Smaller resolutions are not offered, as the launcher is made for a TV.
const LEAST_LINES: u32 = 720;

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
    pub can: Abilities,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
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

/// How the user wants the picture of a display. `None` is automatic.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Picture {
    pub size: Option<(u32, u32)>,
    pub hz: Option<u32>,
    pub hdr: Option<bool>,
}

/// What a display can show, and what it shows now.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Abilities {
    /// The id of the display.
    pub id: String,
    /// Empty if they are not known, or if a program that streams the screen takes care of them.
    pub modes: Vec<Mode>,
    pub native: (u32, u32),
    /// The one that the user chose in Windows, which it goes back to after a session.
    pub own: Mode,
    pub now: Mode,
    /// Whether it is on, or `None` if the display does not have it.
    pub hdr: Option<bool>,
}

impl Abilities {
    /// The resolutions to choose from, with the largest one first.
    pub fn sizes(&self) -> Vec<(u32, u32)> {
        let (width, height) = self.native;
        // 1366x768 is not exactly 16:9.
        let has_shape =
            |mode: &&Mode| (mode.width * height).abs_diff(mode.height * width) < 2 * height;
        let modes = self.modes.iter().filter(has_shape);
        let tall = modes.filter(|mode| mode.height >= LEAST_LINES);
        let mut sizes: Vec<_> = tall.map(|mode| (mode.width, mode.height)).collect();
        sizes.sort_unstable_by(|one, other| other.cmp(one));
        sizes.dedup();
        sizes
    }

    /// The refresh rates to choose from at a resolution, with the highest one first.
    pub fn rates(&self, size: (u32, u32)) -> Vec<u32> {
        let modes = self.modes.iter();
        let of_size = modes.filter(|mode| (mode.width, mode.height) == size);
        let mut rates: Vec<_> = of_size.map(|mode| mode.hz).collect();
        rates.sort_unstable_by(|one, other| other.cmp(one));
        // 59 is 59.94, which nobody tells from 60. The highest of each pair comes first.
        rates.dedup_by(|low, high| *high - *low <= 1);
        rates
    }

    /// The mode for what the user wants. What the display does not have counts as automatic.
    pub fn mode_for(&self, picture: &Picture, is_auto: bool) -> Mode {
        let has = |size: &(u32, u32)| {
            let mut modes = self.modes.iter();
            modes.any(|mode| (mode.width, mode.height) == *size)
        };
        let size = picture.size.filter(has);
        let hz = picture.hz;
        if !is_auto && size.is_none() && hz.is_none() {
            return self.own;
        }
        let own = (self.own.width, self.own.height);
        let size = size.unwrap_or(if is_auto { self.native } else { own });
        let mut modes = self.modes.iter();
        let wanted = modes.find(|mode| (mode.width, mode.height) == size && Some(mode.hz) == hz);
        wanted
            .copied()
            .or_else(|| best(&self.modes, size))
            .unwrap_or(self.own)
    }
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

    /// A monitor that is used at 60 Hz, and is showing something else now.
    fn monitor() -> Abilities {
        let sizes = [
            (1920, 1080),
            (1280, 720),
            (1280, 1024),
            (800, 450),
            (2560, 1440),
        ];
        let rates = [60, 59, 119, 120, 144, 75];
        let modes = sizes
            .iter()
            .flat_map(|(w, h)| rates.map(|hz| mode(*w, *h, hz)));
        // One of them is slower, and Windows lists some more than once.
        let modes = modes.filter(|it| it.width != 2560 || it.hz < 100);
        Abilities {
            id: "monitor".into(),
            modes: modes.clone().chain(modes).collect(),
            native: (1920, 1080),
            own: mode(1920, 1080, 60),
            now: mode(1280, 720, 75),
            hdr: None,
        }
    }

    #[test]
    fn lists_only_what_is_worth_choosing() {
        let monitor = monitor();
        assert_eq!(monitor.sizes(), [(2560, 1440), (1920, 1080), (1280, 720)]);
        assert_eq!(monitor.rates((1920, 1080)), [144, 120, 75, 60]);
        assert_eq!(monitor.rates((2560, 1440)), [75, 60]);
        assert!(Abilities::default().sizes().is_empty());
        // 1366x768 is as wide as it can be.
        let narrow = Abilities {
            modes: vec![mode(1366, 768, 59)],
            native: (1920, 1080),
            ..Abilities::default()
        };
        assert_eq!(narrow.sizes(), [(1366, 768)]);
        assert_eq!(narrow.rates((1366, 768)), [59]);
    }

    #[test]
    fn automatic_is_the_best_only_where_the_launcher_opens_by_itself() {
        let automatic = Picture::default();
        let best = mode(1920, 1080, 144);
        assert_eq!(monitor().mode_for(&automatic, true), best);
        assert_eq!(monitor().mode_for(&automatic, false), mode(1920, 1080, 60));
    }

    #[test]
    fn a_choice_is_followed_as_far_as_the_display_has_it() {
        let wants = |size, hz| Picture {
            size,
            hz,
            hdr: None,
        };
        let cases = [
            (wants(Some((2560, 1440)), None), mode(2560, 1440, 75)),
            (wants(Some((1280, 720)), Some(120)), mode(1280, 720, 120)),
            (wants(None, Some(75)), mode(1920, 1080, 75)),
            // It does not have these.
            (wants(Some((2560, 1440)), Some(144)), mode(2560, 1440, 75)),
            (wants(Some((3840, 2160)), Some(120)), mode(1920, 1080, 120)),
        ];
        for (picture, expected) in cases {
            for is_auto in [true, false] {
                assert_eq!(monitor().mode_for(&picture, is_auto), expected);
            }
        }
        // Without its modes, it stays as it is.
        let unknown = Abilities {
            modes: Vec::new(),
            ..monitor()
        };
        let picture = wants(Some((1280, 720)), None);
        assert_eq!(unknown.mode_for(&picture, true), unknown.own);
    }

    #[test]
    fn the_id_is_the_model_and_the_name() {
        // As Windows gives them for a real monitor.
        assert_eq!(id(44048, 41326, "DELL S2421HGF"), "DELA16E DELL S2421HGF");
        assert_eq!(id(44048, 41326, ""), "DELA16E");
    }
}
