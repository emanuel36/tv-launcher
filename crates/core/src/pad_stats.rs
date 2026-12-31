//! Drift of the sticks and time of use of a controller.

use std::time::Duration;

use crate::pad_input::Sample;

/// How long the sticks have to be left alone to measure them.
const REST: Duration = Duration::from_secs(2);
/// Farther than this, in %, someone is moving the stick.
const MOVED: u8 = 25;

/// Follows one controller.
#[derive(Debug, Default)]
pub struct PadStats {
    connected: Option<Duration>,
    /// Since when the sticks are being measured, and the farthest that they went.
    since: Duration,
    farthest: [u8; 2],
    drift: Option<[u8; 2]>,
}

impl PadStats {
    /// Takes a sample, or `None` while disconnected. `now` is any clock that only moves forward.
    pub fn update(&mut self, now: Duration, sample: Option<Sample>) {
        let Some(sample) = sample else {
            *self = Self::default();
            return;
        };
        if self.connected.is_none() {
            (self.connected, self.since) = (Some(now), now);
        }
        let sticks = [(sample.x, sample.y), sample.right].map(|(x, y)| distance(x, y));
        if sticks.iter().any(|distance| *distance > MOVED) {
            (self.since, self.farthest) = (now, [0; 2]);
            return;
        }
        self.farthest = std::array::from_fn(|stick| self.farthest[stick].max(sticks[stick]));
        if now.saturating_sub(self.since) >= REST {
            self.drift = Some(self.farthest);
            (self.since, self.farthest) = (now, [0; 2]);
        }
    }

    pub fn is_connected(&self) -> bool {
        self.connected.is_some()
    }

    /// The last measurement in %, left and right.
    pub fn drift(&self) -> Option<[u8; 2]> {
        self.drift
    }

    pub fn minutes(&self, now: Duration) -> u32 {
        let time = now.saturating_sub(self.connected.unwrap_or(now));
        u32::try_from(time.as_secs() / 60).unwrap_or(u32::MAX)
    }
}

/// How far a stick is from the center, in %.
fn distance(x: i16, y: i16) -> u8 {
    let part = f32::from(x).hypot(f32::from(y)) / f32::from(i16::MAX);
    (part * 100.0).round().min(100.0) as u8
}
#[cfg(test)]
mod tests {
    use super::*;

    fn at(x: i16) -> Option<Sample> {
        Some(Sample {
            right: (0, x),
            ..Sample::default()
        })
    }

    #[test]
    fn a_moving_stick_has_no_drift() {
        let mut stats = PadStats::default();
        for ms in (0..1900).step_by(100) {
            stats.update(Duration::from_millis(ms), at(655));
        }
        // Moved just before the time is over.
        stats.update(Duration::from_millis(1900), at(20_000));
        stats.update(Duration::from_millis(2000), at(655));
        assert_eq!(stats.drift(), None);
        for ms in (2100..4000).step_by(100) {
            stats.update(
                Duration::from_millis(ms),
                at(if ms == 3000 { 983 } else { 655 }),
            );
        }
        assert_eq!(stats.drift(), Some([0, 3]));
    }

    #[test]
    fn counts_from_the_connection() {
        let mut stats = PadStats::default();
        stats.update(Duration::from_secs(60), at(0));
        assert_eq!(stats.minutes(Duration::from_secs(60 + 119)), 1);
        stats.update(Duration::from_secs(200), None);
        assert_eq!(stats.minutes(Duration::from_secs(300)), 0);
    }
}
