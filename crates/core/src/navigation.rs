//! Movement of the row of covers.

use std::time::Duration;

use crate::carousel::LOOP_FROM;

/// How long it takes to go to the next game.
const MOVE: Duration = Duration::from_millis(380);
/// Control points of the design's `cubic-bezier(0.32, 0.72, 0, 1)`.
const CURVE: [(f32, f32); 2] = [(0.32, 0.72), (0.0, 1.0)];

/// The selected game and the movement towards it.
#[derive(Clone, Debug)]
pub struct Navigation {
    count: usize,
    from: f32,
    to: f32,
    started: Option<Duration>,
}

impl Navigation {
    pub fn new(count: usize) -> Self {
        Self::at(count, 0)
    }

    /// Starts still, on a given game.
    pub fn at(count: usize, selected: usize) -> Self {
        let place = selected as f32;
        Self {
            count,
            from: place,
            to: place,
            started: None,
        }
    }

    /// Goes to the next game (1) or to the previous one (-1), from wherever the row is now.
    pub fn press(&mut self, now: Duration, direction: i32) {
        let mut to = self.to + direction as f32;
        if self.count < LOOP_FROM {
            to = to.clamp(0.0, self.count.saturating_sub(1) as f32);
        }
        if to != self.to {
            self.from = self.position(now);
            self.to = to;
            self.started = Some(now);
        }
    }

    /// Where the row is. It keeps growing when it goes around, as the layout does the looping.
    pub fn position(&self, now: Duration) -> f32 {
        match self.progress(now) {
            Some(progress) => self.from + (self.to - self.from) * ease(progress),
            None => self.to,
        }
    }

    pub fn is_moving(&self, now: Duration) -> bool {
        self.progress(now).is_some()
    }

    /// Index of the selected game, even before the row gets there.
    pub fn selected(&self) -> usize {
        (self.to as i64).rem_euclid(self.count.max(1) as i64) as usize
    }

    fn progress(&self, now: Duration) -> Option<f32> {
        let elapsed = now.saturating_sub(self.started?);
        (elapsed < MOVE).then(|| elapsed.as_secs_f32() / MOVE.as_secs_f32())
    }
}

/// Value of the curve at a moment from 0 to 1.
fn ease(moment: f32) -> f32 {
    let bezier = |t: f32, a: f32, b: f32| {
        let rest = 1.0 - t;
        3.0 * rest * rest * t * a + 3.0 * rest * t * t * b + t * t * t
    };
    let [(x1, y1), (x2, y2)] = CURVE;
    let (mut low, mut high) = (0.0, 1.0);
    for _ in 0..20 {
        let middle = (low + high) / 2.0;
        if bezier(middle, x1, x2) < moment {
            low = middle
        } else {
            high = middle
        }
    }
    if moment <= 0.0 {
        0.0
    } else {
        bezier((low + high) / 2.0, y1, y2)
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    fn ms(value: u64) -> Duration {
        Duration::from_millis(value)
    }

    #[test]
    fn moves_one_game_in_380_ms() {
        let mut navigation = Navigation::new(5);
        navigation.press(ms(0), 1);
        assert_eq!(navigation.position(ms(0)), 0.0);
        assert!(navigation.is_moving(ms(379)));
        assert_eq!(navigation.position(ms(380)), 1.0);
        assert!(!navigation.is_moving(ms(380)));
    }

    #[test]
    fn a_second_press_continues_from_where_it_is() {
        let mut navigation = Navigation::new(5);
        navigation.press(ms(0), 1);
        let before = navigation.position(ms(100));
        navigation.press(ms(100), 1);
        assert!((navigation.position(ms(101)) - before).abs() < 0.01);
        assert_eq!(navigation.position(ms(480)), 2.0);
    }

    #[test]
    fn two_games_stop_at_the_end() {
        let mut navigation = Navigation::new(2);
        navigation.press(ms(0), 1);
        navigation.press(ms(1000), 1);
        assert_eq!(navigation.position(ms(2000)), 1.0);
    }

    #[test]
    fn no_games_do_not_move() {
        let mut navigation = Navigation::new(0);
        navigation.press(ms(0), 1);
        assert_eq!(navigation.position(ms(1000)), 0.0);
        assert!(!navigation.is_moving(ms(1)));
    }
}
