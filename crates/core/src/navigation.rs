//! Movement of the row of covers.

use std::time::Duration;

use crate::carousel::LOOP_FROM;
use crate::transition::{Curve, Transition};

/// How long it takes to go to the next game.
const MOVE: Duration = Duration::from_millis(380);

/// The selected game and the movement towards it.
#[derive(Clone, Debug)]
pub struct Navigation {
    count: usize,
    row: Transition,
}

impl Navigation {
    pub fn new(count: usize) -> Self {
        Self::at(count, 0)
    }

    /// Starts still, on a given game.
    pub fn at(count: usize, selected: usize) -> Self {
        Self {
            count,
            row: Transition::new(selected as f32, MOVE, Curve::Smooth),
        }
    }

    /// Goes to the next game (1) or to the previous one (-1), from wherever the row is now.
    pub fn press(&mut self, now: Duration, direction: i32) {
        let mut to = self.row.target() + direction as f32;
        if self.count < LOOP_FROM {
            to = to.clamp(0.0, self.count.saturating_sub(1) as f32);
        }
        self.row.go(now, to);
    }

    /// Where the row is. It keeps growing when it goes around, as the layout does the looping.
    pub fn position(&self, now: Duration) -> f32 {
        self.row.at(now)
    }

    /// Ends the movement at once.
    pub fn settle(&mut self) {
        self.row.settle();
    }

    pub fn is_moving(&self, now: Duration) -> bool {
        self.row.is_moving(now)
    }

    /// Index of the selected game, even before the row gets there.
    pub fn selected(&self) -> usize {
        (self.row.target() as i64).rem_euclid(self.count.max(1) as i64) as usize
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
