//! Follows the game that was opened, from the request until it closes.

use std::time::Duration;

use crate::game::{Status, Stuck};
use crate::game_watch::{GameWatch, WatchEvent};

/// How long a game may take to show a window.
const TIME_TO_APPEAR: Duration = Duration::from_secs(60);
/// A small window that stays this long is taken as the game, such as a launcher of its own.
const SMALL_WINDOW: Duration = Duration::from_secs(10);
/// How long a game may take to close when asked.
const TIME_TO_CLOSE: Duration = Duration::from_secs(10);
/// How long after a question of the game its end still leads to the next one.
const TIME_TO_ANSWER: Duration = Duration::from_secs(60);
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
    /// The game to open when this one ends, and until when that still makes sense.
    next: Option<(String, Option<Duration>)>,
    /// The next game, once the one before it ended.
    ready: Option<String>,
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
        phase: Phase,
    },
}

/// What happens to a game that is running.
#[derive(Clone, Copy, Debug)]
enum Phase {
    Playing,
    /// Asked to close, since then.
    Closing(Duration),
    Stuck(Stuck),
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
            State::Running { id, phase, .. } => match phase {
                Phase::Playing => Status::Running(id.clone()),
                Phase::Closing(_) => Status::Closing(id.clone()),
                Phase::Stuck(stuck) => Status::Stuck(id.clone(), *stuck),
            },
        }
    }

    /// Asks for a game. `now` is any clock that only moves forward.
    pub fn play(&mut self, now: Duration, id: &str) -> Play {
        match &mut self.state {
            State::Running {
                id: running, phase, ..
            } if running == id => {
                // The user goes back to it, so it no longer has to close.
                *phase = Phase::Playing;
                self.next = None;
                Play::ShowGame
            }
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

    /// The running game was asked to close, and `next` opens after it. Returns whether there is one
    /// to close.
    pub fn close(&mut self, now: Duration, next: Option<String>) -> bool {
        match &mut self.state {
            State::Running { phase, .. } if !matches!(phase, Phase::Closing(_)) => {
                *phase = Phase::Closing(now);
                self.next = next.map(|id| (id, None));
                true
            }
            _ => false,
        }
    }

    /// The game asks something in a window of its own, so it is up to the user now.
    pub fn asked(&mut self, now: Duration) {
        self.set_phase(Phase::Playing);
        if let Some((_, until)) = &mut self.next {
            *until = Some(now + TIME_TO_ANSWER);
        }
    }

    /// Returns whether the game just took too long to close. `frozen` is whether it stopped
    /// answering Windows.
    pub fn check_stuck(&mut self, now: Duration, frozen: bool) -> bool {
        let State::Running { phase, .. } = &mut self.state else {
            return false;
        };
        let Phase::Closing(since) = *phase else {
            return false;
        };
        let is_late = now.saturating_sub(since) >= TIME_TO_CLOSE;
        if is_late {
            *phase = Phase::Stuck(if frozen {
                Stuck::Frozen
            } else {
                Stuck::StillOpen
            });
        }
        is_late
    }

    pub fn keep_waiting(&mut self, now: Duration) {
        self.set_phase(Phase::Closing(now));
    }

    /// Windows does not allow ending the game.
    pub fn deny(&mut self) {
        self.set_phase(Phase::Stuck(Stuck::Denied));
    }

    /// Leaves out the game that would open after this one.
    pub fn forget_next(&mut self) {
        self.next = None;
    }

    /// The game to open now that the one before it ended. Given only once.
    pub fn take_next(&mut self) -> Option<String> {
        self.ready.take()
    }

    fn set_phase(&mut self, new: Phase) {
        if let State::Running { phase, .. } = &mut self.state {
            *phase = new;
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
                        phase: Phase::Playing,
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
                let next = self.next.take();
                self.ready = next
                    .filter(|(_, until)| until.is_none_or(|until| now <= until))
                    .map(|(id, _)| id);
                Some(Change::Ended)
            }
        }
    }
}
/// Decides whether the opening screen stays above the other windows, such as those that Steam shows
/// while it opens a game. One that stays for long may be asking something, so it is let through.
#[derive(Debug, Default)]
pub struct Cover {
    /// The window under the screen, and since when.
    other: Option<(isize, Duration)>,
    gave_up: bool,
}

impl Cover {
    const LONGEST: Duration = Duration::from_secs(10);

    /// `opening` is whether the user watches a game open, and `other` is the window that has the
    /// front instead of the interface.
    pub fn update(&mut self, now: Duration, opening: bool, other: Option<isize>) -> bool {
        if !opening {
            *self = Self::default();
            return false;
        }
        self.other = other.map(|window| match self.other {
            Some((same, since)) if same == window => (same, since),
            _ => (window, now),
        });
        self.gave_up |= self
            .other
            .is_some_and(|(_, since)| now.saturating_sub(since) >= Self::LONGEST);
        !self.gave_up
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

    /// Ends the running game from this second on, and returns the game that comes next.
    fn next_after_the_end(session: &mut Session, from: u64) -> Option<String> {
        assert_eq!(session.update(s(from), false, Window::None), None);
        assert_eq!(session.take_next(), None);
        assert_eq!(
            session.update(s(from + 5), false, Window::None),
            Some(Ended)
        );
        session.take_next()
    }

    #[test]
    fn ten_seconds_to_close() {
        for (frozen, stuck) in [(true, Stuck::Frozen), (false, Stuck::StillOpen)] {
            let mut session = running();
            assert!(session.close(s(20), None));
            assert_eq!(session.status(), Status::Closing("a".into()));
            assert!(!session.check_stuck(s(29), frozen));
            assert!(session.check_stuck(s(30), frozen));
            assert_eq!(session.status(), Status::Stuck("a".into(), stuck));
            assert!(!session.check_stuck(s(50), frozen));
        }
    }

    #[test]
    fn waiting_more_starts_again() {
        let mut session = running();
        session.close(s(20), None);
        session.check_stuck(s(30), true);
        session.keep_waiting(s(33));
        assert_eq!(session.status(), Status::Closing("a".into()));
        assert!(!session.check_stuck(s(42), true));
        assert!(session.check_stuck(s(43), true));
    }

    #[test]
    fn the_end_counts_while_closing_or_stuck() {
        let mut session = running();
        session.close(s(20), None);
        assert_eq!(next_after_the_end(&mut session, 21), None);
        assert_eq!(session.status(), Status::Idle);
        let mut session = running();
        session.close(s(20), None);
        session.check_stuck(s(30), false);
        session.deny();
        assert_eq!(session.status(), Status::Stuck("a".into(), Stuck::Denied));
        assert_eq!(next_after_the_end(&mut session, 40), None);
    }

    #[test]
    fn the_next_game_waits_for_the_end() {
        let mut session = running();
        session.close(s(20), Some("b".into()));
        assert_eq!(next_after_the_end(&mut session, 22), Some("b".into()));
        assert_eq!(session.take_next(), None);
    }

    #[test]
    fn the_next_game_is_forgotten() {
        let asked = || {
            let mut session = running();
            session.close(s(20), Some("b".into()));
            session.asked(s(21));
            assert_eq!(session.status(), Status::Running("a".into()));
            session
        };
        // Yes, soon after the question.
        assert_eq!(next_after_the_end(&mut asked(), 41), Some("b".into()));
        // No, and the game went on.
        assert_eq!(next_after_the_end(&mut asked(), 82), None);
        let mut session = asked();
        session.forget_next();
        assert_eq!(next_after_the_end(&mut session, 41), None);
    }

    #[test]
    fn seeing_a_stuck_game_resumes_it() {
        let mut session = running();
        session.close(s(20), Some("b".into()));
        session.check_stuck(s(30), false);
        assert_eq!(session.play(s(31), "b"), Play::Busy);
        assert_eq!(session.play(s(31), "a"), Play::ShowGame);
        assert_eq!(session.status(), Status::Running("a".into()));
        assert_eq!(next_after_the_end(&mut session, 32), None);
    }

    #[test]
    fn nothing_to_close() {
        assert!(!Session::new().close(s(1), None));
        assert!(!opening().close(s(1), None));
        let mut session = running();
        assert!(session.close(s(20), None));
        assert!(!session.close(s(21), None));
    }

    #[test]
    fn covers_for_ten_seconds() {
        let mut cover = Cover::default();
        assert!(!cover.update(s(0), false, Some(1)));
        assert!(cover.update(s(1), true, None));
        assert!(cover.update(s(2), true, Some(1)));
        // Another window starts the count again.
        assert!(cover.update(s(8), true, Some(2)));
        assert!(cover.update(s(17), true, Some(2)));
        assert!(!cover.update(s(18), true, Some(2)));
        // It stays uncovered, whatever comes to the front, until the next game.
        assert!(!cover.update(s(19), true, Some(3)));
        assert!(!cover.update(s(20), true, None));
        assert!(!cover.update(s(21), false, None));
        assert!(cover.update(s(22), true, Some(2)));
    }
}
