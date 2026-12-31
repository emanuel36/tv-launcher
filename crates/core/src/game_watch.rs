//! Decides when a game started and ended, from whether any of its processes is alive.

use std::time::Duration;

/// What changed since the last update.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WatchEvent {
    Started,
    Ended,
}

/// Follows one game. Some games close and open again by themselves, so an end only counts after
/// no process was alive for the whole grace period.
#[derive(Debug)]
pub struct GameWatch {
    grace: Duration,
    running: bool,
    gone_since: Option<Duration>,
}

impl GameWatch {
    pub fn new(grace: Duration) -> Self {
        Self {
            grace,
            running: false,
            gone_since: None,
        }
    }

    /// `now` is any clock that only moves forward; `alive` is whether the game has a process.
    pub fn update(&mut self, now: Duration, alive: bool) -> Option<WatchEvent> {
        if alive {
            self.gone_since = None;
            return (!std::mem::replace(&mut self.running, true)).then_some(WatchEvent::Started);
        }
        if !self.running {
            return None;
        }
        let gone_since = *self.gone_since.get_or_insert(now);
        if now.saturating_sub(gone_since) < self.grace {
            return None;
        }
        self.running = false;
        self.gone_since = None;
        Some(WatchEvent::Ended)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn s(seconds: u64) -> Duration {
        Duration::from_secs(seconds)
    }

    fn started_at(now: Duration) -> GameWatch {
        let mut watch = GameWatch::new(s(5));
        assert_eq!(watch.update(now, true), Some(WatchEvent::Started));
        watch
    }

    #[test]
    fn reports_start_once() {
        let mut w = GameWatch::new(s(5));
        assert_eq!(w.update(s(0), false), None);
        assert_eq!(w.update(s(1), true), Some(WatchEvent::Started));
        assert_eq!(w.update(s(2), true), None);
    }

    #[test]
    fn restart_within_grace_is_not_an_end() {
        let mut w = started_at(s(1));
        assert_eq!(w.update(s(2), false), None);
        assert_eq!(w.update(s(6), true), None);
        assert_eq!(w.update(s(7), false), None);
        assert_eq!(w.update(s(11), false), None);
    }

    #[test]
    fn reports_end_once_after_grace() {
        let mut w = started_at(s(1));
        assert_eq!(w.update(s(2), false), None);
        assert_eq!(w.update(s(7), false), Some(WatchEvent::Ended));
        assert_eq!(w.update(s(8), false), None);
    }

    #[test]
    fn can_start_again_after_an_end() {
        let mut w = started_at(s(1));
        w.update(s(2), false);
        w.update(s(7), false);
        assert_eq!(w.update(s(9), true), Some(WatchEvent::Started));
    }
}
