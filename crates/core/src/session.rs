//! Follows the game that was opened, from the request until it closes.

use std::time::Duration;

use crate::game::Status;
use crate::game_watch::{GameWatch, WatchEvent};

/// How long a game may take to show a window.
const TIME_TO_APPEAR: Duration = Duration::from_secs(60);
/// A small window that stays this long is taken as the game, such as a launcher of its own.
const SMALL_WINDOW: Duration = Duration::from_secs(10);
/// A game without processes for this long has ended, and is not just restarting.
pub const GRACE: Duration = Duration::from_secs(5);

/// The largest window of the game right now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Window {
    None,
    Small,
    Large,
}

/// What to do when the user asks for a game.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Play {
    Open,
    /// It is already running.
    ShowGame,
    /// Another one is open, or this one is still opening.
    Busy,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    Appeared,
    TimedOut,
    Ended,
}

/// The game of the moment, if there is one.
#[derive(Debug, Default)]
pub struct Session {
    state: State,
}

#[derive(Debug, Default)]
enum State {
    #[default]
    Idle,
    /// Asked for, without a window yet. After the time is over, the wait goes on in silence.
    Waiting {
        id: String,
        since: Duration,
        small_since: Option<Duration>,
        timed_out: bool,
    },
    Running {
        id: String,
        watch: GameWatch,
    },
}

impl Session {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn status(&self) -> Status {
        match &self.state {
            State::Idle => Status::Idle,
            State::Waiting {
                id,
                timed_out: false,
                ..
            } => Status::Opening(id.clone()),
            State::Waiting {
                id,
                timed_out: true,
                ..
            } => Status::TimedOut(id.clone()),
            State::Running { id, .. } => Status::Running(id.clone()),
        }
    }

    /// Asks for a game. `now` is any clock that only moves forward.
    pub fn play(&mut self, now: Duration, id: &str) -> Play {
        match &self.state {
            State::Running { id: running, .. } if running == id => Play::ShowGame,
            State::Running { .. }
            | State::Waiting {
                timed_out: false, ..
            } => Play::Busy,
            State::Idle
            | State::Waiting {
                timed_out: true, ..
            } => {
                self.state = State::Waiting {
                    id: id.to_owned(),
                    since: now,
                    small_since: None,
                    timed_out: false,
                };
                Play::Open
            }
        }
    }

    /// Windows finished opening the game, which may have waited for an answer of the user.
    pub fn opened(&mut self, now: Duration) {
        if let State::Waiting {
            since,
            timed_out: false,
            ..
        } = &mut self.state
        {
            *since = now;
        }
    }

    /// The game could not even be asked for, so there is nothing to wait for.
    pub fn give_up(&mut self) {
        if let State::Waiting { timed_out, .. } = &mut self.state {
            *timed_out = true;
        }
    }

    /// Takes what is seen of the game now: whether it has a process, and its window.
    pub fn update(&mut self, now: Duration, alive: bool, window: Window) -> Option<Change> {
        match &mut self.state {
            State::Idle => None,
            State::Waiting {
                id,
                since,
                small_since,
                timed_out,
            } => {
                let small_for = match window {
                    Window::Small => now.saturating_sub(*small_since.get_or_insert(now)),
                    Window::None | Window::Large => {
                        *small_since = None;
                        Duration::ZERO
                    }
                };
                if window == Window::Large || small_for >= SMALL_WINDOW {
                    let mut watch = GameWatch::new(GRACE);
                    watch.update(now, true);
                    self.state = State::Running {
                        id: std::mem::take(id),
                        watch,
                    };
                    return Some(Change::Appeared);
                }
                let late = !*timed_out && now.saturating_sub(*since) >= TIME_TO_APPEAR;
                *timed_out |= late;
                late.then_some(Change::TimedOut)
            }
            State::Running { watch, .. } => {
                if watch.update(now, alive) != Some(WatchEvent::Ended) {
                    return None;
                }
                self.state = State::Idle;
                Some(Change::Ended)
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::Change::*;
    use super::*;

    fn s(seconds: u64) -> Duration {
        Duration::from_secs(seconds)
    }

    /// A session where the game `a` was asked for at 0 s.
    fn opening() -> Session {
        let mut session = Session::new();
        assert_eq!(session.play(s(0), "a"), Play::Open);
        assert_eq!(session.status(), Status::Opening("a".into()));
        session
    }

    fn running() -> Session {
        let mut session = opening();
        assert_eq!(session.update(s(1), true, Window::Large), Some(Appeared));
        session
    }

    #[test]
    fn appears_with_a_large_window() {
        let mut session = opening();
        assert_eq!(session.update(s(5), true, Window::None), None);
        assert_eq!(session.update(s(6), true, Window::Large), Some(Appeared));
        assert_eq!(session.status(), Status::Running("a".into()));
        assert_eq!(session.update(s(7), true, Window::Large), None);
    }

    #[test]
    fn a_small_window_counts_after_10_s() {
        let mut session = opening();
        assert_eq!(session.update(s(5), true, Window::Small), None);
        assert_eq!(session.update(s(14), true, Window::Small), None);
        assert_eq!(session.update(s(15), true, Window::Small), Some(Appeared));
    }

    #[test]
    fn a_small_window_that_closes_starts_over() {
        let mut session = opening();
        session.update(s(5), true, Window::Small);
        session.update(s(10), true, Window::None);
        assert_eq!(session.update(s(12), true, Window::Small), None);
        assert_eq!(session.update(s(21), true, Window::Small), None);
        assert_eq!(session.update(s(22), true, Window::Small), Some(Appeared));
    }

    #[test]
    fn times_out_once_at_60_s() {
        let mut session = opening();
        assert_eq!(session.update(s(59), false, Window::None), None);
        assert_eq!(session.update(s(60), false, Window::None), Some(TimedOut));
        assert_eq!(session.status(), Status::TimedOut("a".into()));
        assert_eq!(session.update(s(61), false, Window::None), None);
    }

    #[test]
    fn a_late_window_still_appears() {
        let mut session = opening();
        session.update(s(60), true, Window::None);
        assert_eq!(session.update(s(90), true, Window::Large), Some(Appeared));
        assert_eq!(session.status(), Status::Running("a".into()));
    }

    #[test]
    fn a_restart_while_opening_is_not_an_end() {
        let mut session = opening();
        session.update(s(2), true, Window::None);
        session.update(s(3), false, Window::None);
        assert_eq!(session.update(s(20), false, Window::None), None);
        assert_eq!(session.update(s(25), true, Window::Large), Some(Appeared));
    }

    #[test]
    fn ends_5_s_after_the_last_process() {
        let mut session = running();
        assert_eq!(session.update(s(100), false, Window::None), None);
        assert_eq!(session.update(s(104), false, Window::None), None);
        assert_eq!(session.update(s(105), false, Window::None), Some(Ended));
        assert_eq!(session.status(), Status::Idle);
    }

    #[test]
    fn a_second_game_is_refused() {
        let mut session = opening();
        assert_eq!(session.play(s(1), "a"), Play::Busy);
        assert_eq!(session.play(s(1), "b"), Play::Busy);
        let mut session = running();
        assert_eq!(session.play(s(2), "b"), Play::Busy);
        assert_eq!(session.play(s(2), "a"), Play::ShowGame);
    }

    #[test]
    fn a_failure_to_open_is_a_timeout_at_once() {
        let mut session = opening();
        session.give_up();
        assert_eq!(session.status(), Status::TimedOut("a".into()));
        assert_eq!(session.update(s(70), false, Window::None), None);
        assert_eq!(session.play(s(71), "a"), Play::Open);
        // It means nothing for a game that is running.
        let mut session = running();
        session.give_up();
        assert_eq!(session.status(), Status::Running("a".into()));
    }

    #[test]
    fn the_time_to_appear_counts_from_when_windows_opened_it() {
        let mut session = opening();
        session.opened(s(50));
        assert_eq!(session.update(s(109), false, Window::None), None);
        let late = session.update(s(110), false, Window::None);
        assert_eq!(late, Some(Change::TimedOut));
        // Too late to take the message back.
        session.opened(s(111));
        assert_eq!(session.status(), Status::TimedOut("a".into()));
    }

    #[test]
    fn can_try_again_after_a_timeout() {
        let mut session = opening();
        session.update(s(60), false, Window::None);
        assert_eq!(session.play(s(70), "a"), Play::Open);
        assert_eq!(session.update(s(129), false, Window::None), None);
        assert_eq!(session.update(s(130), false, Window::None), Some(TimedOut));
    }
}
