//! Reads what PlayStation controllers send, as if they were Xbox ones.

use crate::gesture::{GUIDE, MENU, VIEW};
use crate::pad_input::{
    DPAD_DOWN, DPAD_LEFT, DPAD_RIGHT, DPAD_UP, PAD_A, PAD_B, PAD_L, PAD_R, PAD_X, PAD_Y, Sample,
};

/// Ids of the DualShock 4, its adapter, and both kinds of DualSense.
const DUALSHOCK: [u16; 3] = [0x05C4, 0x09CC, 0x0BA0];
const DUALSENSE: [u16; 2] = [0x0CE6, 0x0DF2];
/// Size of what a DualSense sends over a cable, where its buttons are in another place.
const OVER_CABLE: usize = 64;
/// The D-pad, from up and clockwise. Any other value is released.
const DIRECTIONS: [u16; 8] = [
    DPAD_UP,
    DPAD_UP | DPAD_RIGHT,
    DPAD_RIGHT,
    DPAD_DOWN | DPAD_RIGHT,
    DPAD_DOWN,
    DPAD_DOWN | DPAD_LEFT,
    DPAD_LEFT,
    DPAD_UP | DPAD_LEFT,
];

pub fn is_known(product: u16) -> bool {
    DUALSHOCK.contains(&product) || DUALSENSE.contains(&product)
}

/// The state in one report, or `None` if it tells something else.
pub fn sample(product: u16, report: &[u8]) -> Option<Sample> {
    let is_dualsense = DUALSENSE.contains(&product);
    let (sticks, buttons) = match (report.first()?, is_dualsense) {
        _ if !is_known(product) => return None,
        (0x01, true) if report.len() == OVER_CABLE => (1, 8),
        (0x01, _) => (1, 5),
        (0x11, false) => (3, 7),
        (0x31, true) => (2, 9),
        _ => return None,
    };
    let &[x, y, right_x, right_y] = report.get(sticks..sticks + 4)? else {
        return None;
    };
    let &[first, second, third] = report.get(buttons..buttons + 3)? else {
        return None;
    };
    let pressed = [
        (first & 0x10 != 0, PAD_X),
        (first & 0x20 != 0, PAD_A),
        (first & 0x40 != 0, PAD_B),
        (first & 0x80 != 0, PAD_Y),
        (second & 0x01 != 0, PAD_L),
        (second & 0x02 != 0, PAD_R),
        (second & 0x10 != 0, VIEW),
        (second & 0x20 != 0, MENU),
        (third & 0x01 != 0, GUIDE),
    ];
    let pressed = pressed.iter().filter(|(is_down, _)| *is_down);
    let direction = DIRECTIONS.get(usize::from(first & 0x0F));
    // From 0 to 255, and down is the largest.
    let across = |value: u8| (i16::from(value) - 128) * 256;
    let up = |value: u8| across(value).saturating_neg();
    Some(Sample {
        buttons: pressed.fold(*direction.unwrap_or(&0), |all, (_, bit)| all | bit),
        x: across(x),
        y: up(y),
        right: (across(right_x), up(right_y)),
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::gesture::{GUIDE, MENU, VIEW};

    /// A report with the sticks and the three bytes of buttons in their places.
    fn report(id: u8, size: usize, sticks: usize, buttons: usize, pressed: [u8; 3]) -> Vec<u8> {
        let mut report = vec![0; size];
        report[0] = id;
        report[sticks..sticks + 4].copy_from_slice(&[128, 128, 128, 128]);
        report[buttons..buttons + 3].copy_from_slice(&pressed);
        report
    }

    #[test]
    fn finds_the_middle_button_in_each_kind_of_report() {
        let pressed = [0x08, 0, 1];
        for (product, report) in [
            (0x09CC, report(0x01, 64, 1, 5, pressed)),
            (0x05C4, report(0x11, 547, 3, 7, pressed)),
            (0x0CE6, report(0x01, 64, 1, 8, pressed)),
            (0x0CE6, report(0x01, 78, 1, 5, pressed)),
            (0x0DF2, report(0x31, 78, 2, 9, pressed)),
        ] {
            let expected = Sample {
                buttons: GUIDE,
                ..Sample::default()
            };
            assert_eq!(sample(product, &report), Some(expected), "{product:x}");
        }
    }

    #[test]
    fn names_the_buttons_by_their_place() {
        let buttons = |pressed| {
            let report = report(0x01, 64, 1, 5, pressed);
            sample(0x09CC, &report).unwrap().buttons
        };
        // Cross, circle, square and triangle are A, B, X and Y.
        assert_eq!(buttons([0x28, 0, 0]), 0x1000);
        assert_eq!(buttons([0x48, 0, 0]), 0x2000);
        assert_eq!(buttons([0x18, 0, 0]), 0x4000);
        assert_eq!(buttons([0x88, 0, 0]), 0x8000);
        assert_eq!(buttons([0x08, 0x03, 0]), 0x0300);
        assert_eq!(buttons([0x08, 0x30, 0]), MENU | VIEW);
        // Up, up and right, left, up and left.
        assert_eq!([0, 1, 6, 7].map(|hat| buttons([hat, 0, 0])), [1, 9, 4, 5]);
        // The touchpad is not a button here.
        assert_eq!(buttons([0x08, 0, 2]), 0);
    }

    #[test]
    fn the_sticks_go_up_as_in_xbox() {
        let mut report = report(0x01, 64, 1, 5, [0x08, 0, 0]);
        report[1..5].copy_from_slice(&[255, 0, 0, 255]);
        let sample = sample(0x09CC, &report).unwrap();
        assert!(sample.x > 32_000 && sample.y > 32_000);
        assert!(sample.right.0 < -32_000 && sample.right.1 < -32_000);
    }

    #[test]
    fn other_reports_say_nothing() {
        assert_eq!(sample(0x09CC, &[0x02; 64]), None);
        assert_eq!(sample(0x09CC, &[0x01, 128, 128]), None);
        assert_eq!(sample(0x09CC, &[]), None);
        assert_eq!(sample(0x028E, &report(0x01, 64, 1, 5, [0x08, 0, 1])), None);
    }
}
