//! All the controllers together, as one.

use std::time::Duration;

use crate::battery::{Battery, Pad};
use crate::game::Button;
use crate::gesture::{Gesture, GestureDetector};
use crate::pad_input::{PadInput, Sample};
use crate::pad_stats::PadStats;

/// Controllers that XInput can read at once.
pub const SLOTS: usize = 4;

/// Steam may show the same controller twice while a game runs. The same thing from another slot
/// within these times is taken as a copy.
const SAME_PRESS: Duration = Duration::from_millis(100);
const SAME_GESTURE: Duration = Duration::from_millis(300);

/// What came from the controllers in one update.
#[derive(Debug, Default, PartialEq)]
pub struct News {
    pub presses: Vec<Button>,
    pub gesture: Option<Gesture>,
    /// Whether there is any controller.
    pub connected: bool,
}

#[derive(Debug, Default)]
pub struct Pads {
    inputs: [PadInput; SLOTS],
    detectors: [GestureDetector; SLOTS],
    /// The last one that counted, with its slot.
    press: Option<(Button, usize, Duration)>,
    gesture: Option<(Gesture, usize, Duration)>,
    held: bool,
    stats: [PadStats; SLOTS],
    /// The last one that someone used.
    used: usize,
}

impl Pads {
    /// Takes the state of each slot, `None` for those without a controller. `now` is any clock that
    /// only moves forward.
    pub fn update(&mut self, now: Duration, samples: [Option<Sample>; SLOTS]) -> News {
        let mut news = News {
            connected: samples.iter().any(Option::is_some),
            ..News::default()
        };
        self.held = samples.iter().flatten().any(|sample| sample.buttons != 0);
        for (slot, sample) in samples.into_iter().enumerate() {
            self.stats[slot].update(now, sample);
            if sample.is_some_and(|sample| sample.in_use()) {
                self.used = slot;
            }
            let press = self.inputs[slot].update(now, sample);
            if let Some(press) = press.filter(|it| is_new(&self.press, *it, slot, now, SAME_PRESS))
            {
                self.press = Some((press, slot, now));
                news.presses.push(press);
            }
            let gesture = self.detectors[slot].update(now, sample.map(|sample| sample.buttons));
            if let Some(gesture) =
                gesture.filter(|it| is_new(&self.gesture, *it, slot, now, SAME_GESTURE))
            {
                self.gesture = Some((gesture, slot, now));
                news.gesture = Some(gesture);
            }
        }
        news
    }

    /// What is known of each connected controller.
    pub fn describe(&self, now: Duration, batteries: [Battery; SLOTS]) -> Vec<Pad> {
        let all = self.stats.iter().zip(batteries).enumerate();
        all.filter(|(_, (stats, _))| stats.is_connected())
            .map(|(slot, (stats, battery))| Pad {
                battery,
                drift: stats.drift(),
                minutes: stats.minutes(now),
                is_last: slot == self.used,
            })
            .collect()
    }

    /// Makes everything that is pressed now do nothing until it is released.
    pub fn ignore_held(&mut self) {
        self.inputs.iter_mut().for_each(PadInput::ignore_held);
        self.detectors
            .iter_mut()
            .for_each(GestureDetector::ignore_held);
    }

    /// Whether no button of any controller was down in the last update.
    pub fn all_released(&self) -> bool {
        !self.held
    }
}

fn is_new<T: PartialEq>(
    last: &Option<(T, usize, Duration)>,
    this: T,
    slot: usize,
    now: Duration,
    limit: Duration,
) -> bool {
    !last.as_ref().is_some_and(|(last, from, when)| {
        *last == this && *from != slot && now.saturating_sub(*when) < limit
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::gesture::{GUIDE, MENU, VIEW};

    const A: u16 = 0x1000;
    const RIGHT: u16 = 0x0008;

    fn sample(buttons: u16) -> Option<Sample> {
        Some(Sample {
            buttons,
            ..Sample::default()
        })
    }

    /// Feeds two slots every 10 ms for some seconds and returns everything that came out.
    fn play(seconds: u64, slots: impl Fn(u64) -> [u16; 2]) -> (Vec<Button>, Vec<Gesture>) {
        let mut pads = Pads::default();
        let (mut presses, mut gestures) = (Vec::new(), Vec::new());
        for ms in (0..seconds * 1000).step_by(10) {
            let [first, second] = slots(ms);
            let samples = [sample(first), None, sample(second), None];
            let news = pads.update(Duration::from_millis(ms), samples);
            presses.extend(news.presses);
            gestures.extend(news.gesture);
        }
        (presses, gestures)
    }

    fn down(ms: u64, from: u64, to: u64, buttons: u16) -> u16 {
        if (from..to).contains(&ms) { buttons } else { 0 }
    }

    #[test]
    fn a_repeated_controller_counts_once() {
        // The second one is a copy, 20 ms late.
        let press = |ms| down(ms, 4000, 4100, RIGHT) | down(ms, 5000, 5100, GUIDE);
        let hold = |ms| down(ms, 6000, 7500, MENU | VIEW);
        let all = |ms: u64| press(ms) | hold(ms);
        let (presses, gestures) = play(8, |ms| [all(ms), all(ms.saturating_sub(20))]);
        assert_eq!(presses, [Button::Right]);
        assert_eq!(gestures, [Gesture::XboxTap, Gesture::MenuViewHold]);
    }

    #[test]
    fn a_held_direction_of_a_repeated_controller_does_not_go_twice_as_fast() {
        let held = |ms| down(ms, 1000, 2000, RIGHT);
        let (alone, _) = play(3, |ms| [held(ms), 0]);
        let (both, _) = play(3, |ms| [held(ms), held(ms.saturating_sub(20))]);
        assert_eq!(both, alone);
    }

    #[test]
    fn two_people_can_press_at_different_times() {
        let (presses, _) = play(2, |ms| {
            [down(ms, 1000, 1050, RIGHT), down(ms, 1200, 1250, RIGHT)]
        });
        assert_eq!(presses, [Button::Right, Button::Right]);
    }

    #[test]
    fn one_person_can_press_fast() {
        let (presses, _) = play(2, |ms| {
            [down(ms, 1000, 1030, A) | down(ms, 1060, 1090, A), 0]
        });
        assert_eq!(presses, [Button::A, Button::A]);
    }

    /// Bringing the launcher to the front may stop the reading for longer than a copy is late.
    #[test]
    fn a_late_copy_does_not_undo_a_call() {
        let read = |pads: &mut Pads, ms, first, second| {
            let samples = [sample(first), sample(second), None, None];
            pads.update(Duration::from_millis(ms), samples).gesture
        };
        let mut pads = Pads::default();
        read(&mut pads, 0, 0, 0);
        assert_eq!(read(&mut pads, 4000, GUIDE, GUIDE), None);
        assert_eq!(read(&mut pads, 4080, 0, GUIDE), Some(Gesture::XboxTap));
        pads.ignore_held();
        assert_eq!(read(&mut pads, 4480, 0, 0), None);
        // The next tap counts again.
        assert_eq!(read(&mut pads, 5000, 0, GUIDE), None);
        assert_eq!(read(&mut pads, 5080, 0, 0), Some(Gesture::XboxTap));

        let both = MENU | VIEW;
        assert_eq!(read(&mut pads, 6000, both, 0), None);
        assert_eq!(read(&mut pads, 6010, both, both), None);
        assert_eq!(
            read(&mut pads, 7000, both, both),
            Some(Gesture::MenuViewHold)
        );
        pads.ignore_held();
        assert_eq!(read(&mut pads, 7400, both, both), None);
        assert_eq!(read(&mut pads, 9000, both, both), None);
    }

    #[test]
    fn describes_those_that_are_connected() {
        let mut pads = Pads::default();
        let batteries = [0, 1, 2, 3].map(Battery::Level);
        let samples = [sample(0), None, sample(A), None];
        pads.update(Duration::from_secs(10), samples);
        let found = pads.describe(Duration::from_secs(130), batteries);
        let found: Vec<_> = found
            .iter()
            .map(|pad| (pad.battery, pad.minutes, pad.is_last))
            .collect();
        let expected = [(Battery::Level(0), 2, false), (Battery::Level(2), 2, true)];
        assert_eq!(found, expected);
    }

    #[test]
    fn knows_what_is_connected_and_held() {
        let mut pads = Pads::default();
        let mut update = |ms, first| {
            let news = pads.update(Duration::from_millis(ms), [first, None, None, None]);
            (news.connected, pads.all_released())
        };
        assert_eq!(update(0, None), (false, true));
        assert_eq!(update(10, sample(A)), (true, false));
        assert_eq!(update(20, sample(0)), (true, true));
    }
}
