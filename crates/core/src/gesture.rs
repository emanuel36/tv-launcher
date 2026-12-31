//! Turns samples of the controller's buttons into the two gestures that open the launcher.

use std::time::Duration;

/// Bits of the buttons, as XInput gives them.
pub const MENU: u16 = 0x0010;
pub const VIEW: u16 = 0x0020;
pub const GUIDE: u16 = 0x0400;

/// Longer than this, the press belongs to Windows, which opens Task View.
const TAP_LIMIT: Duration = Duration::from_millis(600);
const HOLD: Duration = Duration::from_secs(1);
/// The Xbox button also turns the controller on, and that press must do nothing.
const IGNORED_AFTER_CONNECTING: Duration = Duration::from_secs(3);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gesture {
    /// A short press of the Xbox button.
    XboxTap,
    /// Menu and View held together for a second.
    MenuViewHold,
}

/// Follows one controller.
#[derive(Debug, Default)]
pub struct GestureDetector {
    connected_since: Option<Duration>,
    guide_since: Option<Duration>,
    hold: Hold,
    /// Nothing counts until the buttons are released.
    ignores: bool,
}

#[derive(Debug, Default)]
enum Hold {
    #[default]
    Released,
    Since(Duration),
    Reported,
}

impl GestureDetector {
    /// `now` is any clock that only moves forward; `buttons` is `None` while disconnected.
    pub fn update(&mut self, now: Duration, buttons: Option<u16>) -> Option<Gesture> {
        let Some(buttons) = buttons else {
            *self = Self::default();
            return None;
        };
        let connected_since = *self.connected_since.get_or_insert(now);
        self.ignores &= buttons & (GUIDE | MENU | VIEW) != 0;
        if self.ignores {
            return None;
        }
        let tap = self.update_guide(now, connected_since, buttons & GUIDE != 0);
        let hold = self.update_hold(now, buttons & (MENU | VIEW) == MENU | VIEW);
        tap.or(hold)
    }

    /// Makes the buttons that are down now do nothing until they are released.
    pub fn ignore_held(&mut self) {
        self.guide_since = None;
        self.hold = Hold::Released;
        self.ignores = true;
    }

    fn update_guide(
        &mut self,
        now: Duration,
        connected_since: Duration,
        pressed: bool,
    ) -> Option<Gesture> {
        if pressed {
            self.guide_since.get_or_insert(now);
            return None;
        }
        let since = self.guide_since.take()?;
        let is_tap = now.saturating_sub(since) < TAP_LIMIT
            && since.saturating_sub(connected_since) >= IGNORED_AFTER_CONNECTING;
        is_tap.then_some(Gesture::XboxTap)
    }

    fn update_hold(&mut self, now: Duration, pressed: bool) -> Option<Gesture> {
        match self.hold {
            _ if !pressed => self.hold = Hold::Released,
            Hold::Released => self.hold = Hold::Since(now),
            Hold::Since(since) if now.saturating_sub(since) >= HOLD => {
                self.hold = Hold::Reported;
                return Some(Gesture::MenuViewHold);
            }
            Hold::Since(_) | Hold::Reported => {}
        }
        None
    }
}
#[cfg(test)]
mod tests {
    use super::Gesture::*;
    use super::*;

    const BOTH: u16 = MENU | VIEW;

    /// Feeds samples of (milliseconds, buttons) and returns the gestures with their times.
    fn play(samples: &[(u64, Option<u16>)]) -> Vec<(u64, Gesture)> {
        let mut detector = GestureDetector::default();
        samples
            .iter()
            .filter_map(|&(ms, buttons)| {
                Some((ms, detector.update(Duration::from_millis(ms), buttons)?))
            })
            .collect()
    }

    /// The same, with the controller connected since 0 s.
    fn play_connected(samples: &[(u64, Option<u16>)]) -> Vec<(u64, Gesture)> {
        play(&[&[(0, Some(0))], samples].concat())
    }

    #[test]
    fn short_press_is_a_tap() {
        let seen = play_connected(&[(10_000, Some(GUIDE)), (10_200, Some(0))]);
        assert_eq!(seen, [(10_200, XboxTap)]);
    }

    #[test]
    fn long_press_is_not_a_tap() {
        assert_eq!(
            play_connected(&[(10_000, Some(GUIDE)), (10_700, Some(0))]),
            []
        );
    }

    #[test]
    fn press_that_turns_it_on_is_ignored() {
        assert_eq!(
            play(&[(0, None), (10_000, Some(GUIDE)), (10_200, Some(0))]),
            []
        );
    }

    #[test]
    fn tap_soon_after_connecting_is_ignored() {
        let samples = [(10_000, Some(0)), (12_000, Some(GUIDE)), (12_200, Some(0))];
        assert_eq!(play(&samples), []);
    }

    #[test]
    fn both_buttons_for_one_second() {
        let seen = play_connected(&[(10_000, Some(BOTH)), (11_000, Some(BOTH))]);
        assert_eq!(seen, [(11_000, MenuViewHold)]);
    }

    #[test]
    fn hold_fires_once() {
        let samples = [
            (10_000, Some(BOTH)),
            (11_000, Some(BOTH)),
            (13_000, Some(BOTH)),
        ];
        assert_eq!(play_connected(&samples), [(11_000, MenuViewHold)]);
    }

    #[test]
    fn one_button_alone_does_nothing() {
        assert_eq!(
            play_connected(&[(10_000, Some(MENU)), (13_000, Some(MENU))]),
            []
        );
    }

    #[test]
    fn disconnecting_cancels_the_hold() {
        let samples = [(10_000, Some(BOTH)), (10_500, None), (11_000, Some(BOTH))];
        assert_eq!(play_connected(&samples), []);
    }
}
