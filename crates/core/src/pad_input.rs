//! Turns the state of a controller into presses, with repeats while a direction is held.

use std::time::Duration;

use crate::game::Button;

/// Bits of the buttons, as XInput gives them.
const DPAD_UP: u16 = 0x0001;
const DPAD_DOWN: u16 = 0x0002;
const DPAD_LEFT: u16 = 0x0004;
const DPAD_RIGHT: u16 = 0x0008;
const PAD_A: u16 = 0x1000;
const PAD_B: u16 = 0x2000;

/// How far the stick must be pushed to count, and how near the center it is released.
const STICK_PRESSED: u16 = 16_384;
const STICK_RELEASED: u16 = 11_000;

const FIRST_REPEAT: Duration = Duration::from_millis(400);
const REPEAT: Duration = Duration::from_millis(160);
const FAST_REPEAT: Duration = Duration::from_millis(90);
/// Repeats before the fast ones.
const SLOW_REPEATS: u32 = 5;

const BUTTONS: [(Button, u16); 6] = [
    (Button::Left, DPAD_LEFT),
    (Button::Right, DPAD_RIGHT),
    (Button::Up, DPAD_UP),
    (Button::Down, DPAD_DOWN),
    (Button::A, PAD_A),
    (Button::B, PAD_B),
];

/// The buttons and the left stick of a controller. `y` grows upwards.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sample {
    pub buttons: u16,
    pub x: i16,
    pub y: i16,
}

impl Sample {
    /// Whether someone is using the controller, and not just a stick that drifts.
    pub fn in_use(&self) -> bool {
        let is_pushed = |axis: i16| axis.unsigned_abs() >= STICK_PRESSED;
        self.buttons != 0 || is_pushed(self.x) || is_pushed(self.y)
    }
}
/// Follows one controller.
#[derive(Debug, Default)]
pub struct PadInput {
    /// Pressed buttons that were already counted, as bits.
    counted: u16,
    /// Buttons that do nothing until they are released.
    ignored: u16,
    /// Direction of the stick, as the bit of the same direction in the D-pad.
    stick: u16,
    repeat: Option<Repeat>,
}

#[derive(Debug)]
struct Repeat {
    button: Button,
    bit: u16,
    next: Duration,
    count: u32,
}

impl PadInput {
    /// Takes a sample, or `None` while disconnected, and returns the press to act on. `now` is any
    /// clock that only moves forward.
    pub fn update(&mut self, now: Duration, sample: Option<Sample>) -> Option<Button> {
        let Some(sample) = sample else {
            *self = Self::default();
            return None;
        };
        self.stick = stick_direction(self.stick, sample);
        let pressed = sample.buttons | self.stick;
        self.counted &= pressed;
        self.ignored &= pressed;
        self.repeat.take_if(|repeat| pressed & repeat.bit == 0);

        let new = pressed & !self.counted & !self.ignored;
        if let Some((button, bit)) = BUTTONS.into_iter().find(|(_, bit)| new & bit != 0) {
            self.counted |= bit;
            if !matches!(button, Button::A | Button::B) {
                self.repeat = Some(Repeat {
                    button,
                    bit,
                    next: now + FIRST_REPEAT,
                    count: 0,
                });
            }
            return Some(button);
        }
        let repeat = self.repeat.as_mut().filter(|repeat| now >= repeat.next)?;
        repeat.count += 1;
        repeat.next = now
            + if repeat.count < SLOW_REPEATS {
                REPEAT
            } else {
                FAST_REPEAT
            };
        Some(repeat.button)
    }

    /// Makes everything that is pressed now do nothing until it is released. Used when the
    /// launcher comes back, as the user may still hold a button of the game.
    pub fn ignore_held(&mut self) {
        self.ignored = u16::MAX;
        self.repeat = None;
    }
}

fn stick_direction(current: u16, sample: Sample) -> u16 {
    let toward = |bit| match bit {
        DPAD_LEFT => -i32::from(sample.x),
        DPAD_RIGHT => i32::from(sample.x),
        DPAD_UP => i32::from(sample.y),
        _ => -i32::from(sample.y),
    };
    if current != 0 && toward(current) >= i32::from(STICK_RELEASED) {
        return current;
    }
    // The last one wins a tie, so the horizontal ones come at the end.
    [DPAD_DOWN, DPAD_UP, DPAD_LEFT, DPAD_RIGHT]
        .into_iter()
        .max_by_key(|bit| toward(*bit))
        .filter(|bit| toward(*bit) >= i32::from(STICK_PRESSED))
        .unwrap_or(0)
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stick_that_drifts_is_not_in_use() {
        let sample = |buttons, x| Sample { buttons, x, y: 0 };
        assert!(sample(0x0100, 0).in_use());
        assert!(sample(0, i16::MIN).in_use());
        assert!(!sample(0, 4000).in_use());
    }

    fn sample(buttons: u16) -> Option<Sample> {
        Some(Sample {
            buttons,
            x: 0,
            y: 0,
        })
    }

    fn stick(x: i16, y: i16) -> Option<Sample> {
        Some(Sample { buttons: 0, x, y })
    }

    fn ms(value: u64) -> Duration {
        Duration::from_millis(value)
    }

    #[test]
    fn a_press_counts_once() {
        let mut pad = PadInput::default();
        assert_eq!(pad.update(ms(0), sample(DPAD_LEFT)), Some(Button::Left));
        assert_eq!(pad.update(ms(8), sample(DPAD_LEFT)), None);
        assert_eq!(pad.update(ms(16), sample(0)), None);
        assert_eq!(pad.update(ms(24), sample(DPAD_LEFT)), Some(Button::Left));
        // Two at once are both counted, one after the other.
        let mut pad = PadInput::default();
        let first = pad.update(ms(0), sample(PAD_A | PAD_B));
        let second = pad.update(ms(8), sample(PAD_A | PAD_B));
        assert_eq!([first, second], [Some(Button::A), Some(Button::B)]);
    }

    #[test]
    fn a_held_direction_speeds_up() {
        let mut pad = PadInput::default();
        let times: Vec<u64> = (0..1300)
            .filter(|t| pad.update(ms(*t), sample(DPAD_RIGHT)).is_some())
            .collect();
        assert_eq!(times, [0, 400, 560, 720, 880, 1040, 1130, 1220]);
    }

    #[test]
    fn a_and_b_do_not_repeat() {
        for button in [PAD_A, PAD_B] {
            let mut pad = PadInput::default();
            let presses = (0..3000)
                .filter(|t| pad.update(ms(*t), sample(button)).is_some())
                .count();
            assert_eq!(presses, 1);
        }
    }

    #[test]
    fn the_stick_needs_to_be_released() {
        let mut pad = PadInput::default();
        assert_eq!(pad.update(ms(0), stick(15_000, 0)), None);
        assert_eq!(
            pad.update(ms(8), stick(20_000, 18_000)),
            Some(Button::Right)
        );
        assert_eq!(pad.update(ms(16), stick(13_000, 0)), None);
        assert_eq!(pad.update(ms(24), stick(20_000, 0)), None);
        assert_eq!(pad.update(ms(32), stick(9_000, 0)), None);
        assert_eq!(pad.update(ms(40), stick(20_000, 0)), Some(Button::Right));
        assert_eq!(pad.update(ms(48), stick(0, i16::MIN)), Some(Button::Down));
    }

    #[test]
    fn a_button_held_since_the_game_does_nothing() {
        let mut pad = PadInput::default();
        pad.ignore_held();
        assert_eq!(pad.update(ms(0), sample(PAD_A | DPAD_LEFT)), None);
        assert_eq!(pad.update(ms(900), sample(PAD_A)), None);
        assert_eq!(
            pad.update(ms(908), sample(PAD_A | DPAD_LEFT)),
            Some(Button::Left)
        );
        assert_eq!(pad.update(ms(916), sample(0)), None);
        assert_eq!(pad.update(ms(924), sample(PAD_A)), Some(Button::A));
    }

    #[test]
    fn disconnecting_releases_everything() {
        let mut pad = PadInput::default();
        pad.update(ms(0), sample(PAD_A));
        assert_eq!(pad.update(ms(8), None), None);
        assert_eq!(pad.update(ms(16), sample(PAD_A)), Some(Button::A));
    }
}
