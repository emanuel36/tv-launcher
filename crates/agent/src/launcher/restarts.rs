//! How often the interface may be opened again.

use std::collections::VecDeque;
use std::time::Duration;

/// Limits how often the interface is opened again after it closes by itself.
#[derive(Debug, Default)]
pub(super) struct Restarts(VecDeque<Duration>);

impl Restarts {
    const MOST: usize = 3;
    const PERIOD: Duration = Duration::from_secs(60);

    /// Whether it can be opened once more, and counts it if so. `now` is any clock that only moves
    /// forward.
    pub fn allow(&mut self, now: Duration) -> bool {
        while self
            .0
            .front()
            .is_some_and(|first| now.saturating_sub(*first) >= Self::PERIOD)
        {
            self.0.pop_front();
        }
        let allowed = self.0.len() < Self::MOST;
        if allowed {
            self.0.push_back(now);
        }
        allowed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gives_up_after_three_restarts_in_a_minute() {
        let mut restarts = Restarts::default();
        let mut allow = |seconds| restarts.allow(Duration::from_secs(seconds));
        assert!([0, 10, 20].into_iter().all(&mut allow));
        assert!(!allow(30));
        // The first one was more than a minute ago.
        assert!(allow(61));
        assert!(!allow(62));
    }
}
