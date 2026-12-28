//! Values that change smoothly.
//!
//! The interface does not use the animations of Slint, which turn off when Windows has its own
//! animation effects off. The launcher has its own option for that.

use std::time::Duration;

/// How the speed changes along the way. The control points are those of `cubic-bezier` in CSS.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Curve {
    /// Fast at first and slow at the end, for what moves.
    Smooth,
    /// `ease` in CSS, for what fades.
    Ease,
}

impl Curve {
    fn points(self) -> [(f32, f32); 2] {
        match self {
            Self::Smooth => [(0.32, 0.72), (0.0, 1.0)],
            Self::Ease => [(0.25, 0.1), (0.25, 1.0)],
        }
    }

    /// Value of the curve at a moment from 0 to 1.
    fn value(self, moment: f32) -> f32 {
        if moment <= 0.0 {
            return 0.0;
        }
        let bezier = |t: f32, a: f32, b: f32| {
            let rest = 1.0 - t;
            3.0 * rest * rest * t * a + 3.0 * rest * t * t * b + t * t * t
        };
        let [(x1, y1), (x2, y2)] = self.points();
        let (mut low, mut high) = (0.0, 1.0);
        for _ in 0..20 {
            let middle = (low + high) / 2.0;
            if bezier(middle, x1, x2) < moment {
                low = middle
            } else {
                high = middle
            }
        }
        bezier((low + high) / 2.0, y1, y2)
    }
}

/// A value on its way to another. `now` is any clock that only moves forward.
#[derive(Clone, Debug)]
pub struct Transition {
    from: f32,
    to: f32,
    started: Option<Duration>,
    duration: Duration,
    curve: Curve,
}

impl Transition {
    /// Starts still.
    pub fn new(value: f32, duration: Duration, curve: Curve) -> Self {
        Self {
            from: value,
            to: value,
            started: None,
            duration,
            curve,
        }
    }

    /// Goes to a value from wherever it is now.
    pub fn go(&mut self, now: Duration, to: f32) {
        if to != self.to {
            self.from = self.at(now);
            self.to = to;
            self.started = Some(now);
        }
    }

    /// Changes at once.
    pub fn jump(&mut self, to: f32) {
        self.to = to;
        self.started = None;
    }

    /// Ends the movement at once.
    pub fn settle(&mut self) {
        self.started = None;
    }

    pub fn at(&self, now: Duration) -> f32 {
        match self.progress(now) {
            Some(progress) => self.from + (self.to - self.from) * self.curve.value(progress),
            None => self.to,
        }
    }

    /// Where it goes, or where it is if it is still.
    pub fn target(&self) -> f32 {
        self.to
    }

    pub fn is_moving(&self, now: Duration) -> bool {
        self.progress(now).is_some()
    }

    fn progress(&self, now: Duration) -> Option<f32> {
        let elapsed = now.saturating_sub(self.started?);
        (elapsed < self.duration).then_some(elapsed.as_secs_f32() / self.duration.as_secs_f32())
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    const fn ms(value: u64) -> Duration {
        Duration::from_millis(value)
    }

    #[test]
    fn goes_from_one_value_to_another() {
        let mut value = Transition::new(0.0, ms(400), Curve::Ease);
        assert_eq!((value.at(ms(50)), value.is_moving(ms(50))), (0.0, false));
        value.go(ms(100), 1.0);
        assert_eq!(value.at(ms(100)), 0.0);
        // The same as `ease` in CSS.
        assert!((value.at(ms(300)) - 0.8024).abs() < 0.001);
        assert_eq!((value.at(ms(500)), value.is_moving(ms(500))), (1.0, false));
    }

    #[test]
    fn a_change_of_mind_starts_from_where_it_is() {
        let mut value = Transition::new(0.0, ms(400), Curve::Smooth);
        value.go(ms(0), 1.0);
        let middle = value.at(ms(100));
        value.go(ms(100), 0.0);
        assert_eq!(value.at(ms(100)), middle);
        // Asking for the same target again does not start over.
        value.go(ms(300), 0.0);
        assert!(!value.is_moving(ms(500)));
        value.jump(0.5);
        assert_eq!((value.at(ms(501)), value.target()), (0.5, 0.5));
    }
}
