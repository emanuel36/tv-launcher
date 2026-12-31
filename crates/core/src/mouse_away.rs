//! Tells a movement of the mouse on purpose from a bump of the desk.

use std::time::Duration;

/// More than this within `WINDOW` is on purpose. In pixels.
const LEAST: i32 = 20;
const WINDOW: Duration = Duration::from_millis(300);
/// How long the pointer does not count after the controller is used.
const HANDS: Duration = Duration::from_millis(500);

#[derive(Debug, Default)]
pub struct MouseAway {
    /// Recent places, with the last moment when the pointer was in each one.
    recent: Vec<(Duration, (i32, i32))>,
    ignored: Duration,
    /// Nothing counts before the controller is used.
    waits: bool,
}

impl MouseAway {
    /// Takes the place of the pointer and returns whether it was just moved on purpose. `now` is
    /// any clock that only moves forward.
    pub fn update(&mut self, now: Duration, position: (i32, i32)) -> bool {
        if self.waits || now < self.ignored {
            self.recent.clear();
            return false;
        }
        self.recent
            .retain(|(last, _)| now.saturating_sub(*last) <= WINDOW);
        let is_far = |place: (i32, i32)| {
            let (x, y) = (position.0 - place.0, position.1 - place.1);
            x * x + y * y > LEAST * LEAST
        };
        if self.recent.iter().any(|(_, place)| is_far(*place)) {
            self.recent.clear();
            return true;
        }
        match self.recent.last_mut() {
            Some((last, place)) if *place == position => *last = now,
            _ => self.recent.push((now, position)),
        }
        false
    }

    /// Whoever brought the launcher used the mouse, so it stays until the controller is used.
    pub fn wait_for_controller(&mut self) {
        self.waits = true;
    }

    /// The controller is in use now, and Steam may move the pointer with its sticks.
    pub fn use_controller(&mut self, now: Duration) {
        self.waits = false;
        self.ignore_until(now + HANDS);
    }

    /// Something else is about to move the pointer, such as another size of the screen.
    pub fn ignore_until(&mut self, now: Duration) {
        self.ignored = self.ignored.max(now);
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    fn ms(value: u64) -> Duration {
        Duration::from_millis(value)
    }

    /// Moves in a straight line, one step each 10 ms, and counts how often it was on purpose.
    fn count(mouse: &mut MouseAway, start: u64, time: u64, pixels: i32) -> usize {
        let steps = (0..=time).step_by(10);
        steps
            .filter(|step| {
                let x = pixels * *step as i32 / time as i32;
                mouse.update(ms(start + step), (x, 0))
            })
            .count()
    }

    #[test]
    fn a_bump_does_nothing() {
        assert_eq!(count(&mut MouseAway::default(), 0, 100, 15), 0);
        assert_eq!(count(&mut MouseAway::default(), 0, 2000, 40), 0);
    }

    #[test]
    fn a_real_movement_counts_once() {
        let mut mouse = MouseAway::default();
        assert!(!mouse.update(ms(0), (0, 0)));
        // Still for a while, and then away.
        assert!(!mouse.update(ms(5000), (0, 0)));
        assert!(!mouse.update(ms(5010), (15, 0)));
        assert!(mouse.update(ms(5020), (15, 20)));
        assert!(!mouse.update(ms(5030), (15, 20)));
    }

    #[test]
    fn whoever_brought_it_with_the_mouse_can_move_it() {
        let mut mouse = MouseAway::default();
        mouse.wait_for_controller();
        assert_eq!(count(&mut mouse, 0, 1000, 2000), 0);
        mouse.use_controller(ms(5000));
        assert_eq!(count(&mut mouse, 5010, 400, 800), 0);
        assert!(count(&mut mouse, 6000, 100, 200) > 0);
    }

    #[test]
    fn nothing_counts_after_a_change() {
        let mut mouse = MouseAway::default();
        mouse.update(ms(0), (0, 0));
        mouse.ignore_until(ms(2000));
        assert!(!mouse.update(ms(1900), (100, 0)));
        assert!(!mouse.update(ms(2010), (100, 0)));
        assert!(mouse.update(ms(2020), (200, 0)));
    }
}
