//! A new picture on a display, which only stays if the user says that it is good.

use std::time::Duration;

use crate::displays::Picture;

/// How long it stays without an answer.
const ANSWER: Duration = Duration::from_secs(10);

/// What came out of asking for a picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shown {
    /// The display already was like that.
    Same,
    Other,
    Refused,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// Nothing changed, so there is nothing to ask.
    Keep,
    GoBack,
    /// This many seconds are left.
    Tell(u32),
}

#[derive(Debug)]
pub struct Trial {
    /// The id of the display.
    pub id: String,
    pub new: Picture,
    /// The one that is saved.
    pub old: Picture,
    /// The display is not as it was with the old one.
    is_other: bool,
    /// When it goes back. `None` until the new one is there.
    ends: Option<Duration>,
    told: u32,
}

impl Trial {
    pub fn new(id: String, old: Picture, new: Picture) -> Self {
        Self {
            id,
            new,
            old,
            is_other: false,
            ends: None,
            told: 0,
        }
    }

    /// The user chose again before the answer. Returns whether that is another picture to show.
    pub fn choose(&mut self, new: Picture) -> bool {
        let is_new = self.new != new;
        if is_new {
            (self.new, self.ends, self.told) = (new, None, 0);
        }
        is_new
    }

    /// Whether the user can see the new picture, and so say that it is good.
    pub fn is_there(&self) -> bool {
        self.ends.is_some()
    }

    /// The display took a picture, or not. `now` is any clock that only moves forward.
    pub fn shown(&mut self, picture: Picture, shown: Shown, now: Duration) -> Option<Verdict> {
        self.is_other |= shown == Shown::Other;
        if picture != self.new || self.is_there() {
            return None;
        }
        match shown {
            Shown::Refused => return Some(Verdict::GoBack),
            Shown::Same if !self.is_other => return Some(Verdict::Keep),
            Shown::Same | Shown::Other => self.ends = Some(now + ANSWER),
        }
        None
    }

    /// Follows the time. Nobody can answer while the display is not there.
    pub fn follow(&mut self, now: Duration, is_there: bool) -> Option<Verdict> {
        let ends = self.ends.as_mut()?;
        if !is_there {
            *ends = now + ANSWER;
        }
        let left = ends.saturating_sub(now).as_secs_f32().ceil() as u32;
        if left == 0 {
            return Some(Verdict::GoBack);
        }
        (std::mem::replace(&mut self.told, left) != left).then_some(Verdict::Tell(left))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(seconds: f32) -> Duration {
        Duration::from_secs_f32(seconds)
    }

    fn rate(hz: u32) -> Picture {
        Picture {
            hz: Some(hz),
            ..Picture::default()
        }
    }

    fn trial() -> Trial {
        Trial::new("tv".into(), rate(60), rate(120))
    }

    #[test]
    fn it_goes_back_10_s_after_it_is_there() {
        let mut trial = trial();
        // The display may take long.
        assert_eq!(trial.follow(s(60.0), true), None);
        assert_eq!(trial.shown(rate(120), Shown::Other, s(61.0)), None);
        assert_eq!(trial.follow(s(61.0), true), Some(Verdict::Tell(10)));
        assert_eq!(trial.follow(s(61.5), true), None);
        assert_eq!(trial.follow(s(62.0), true), Some(Verdict::Tell(9)));
        assert_eq!(trial.follow(s(70.9), true), Some(Verdict::Tell(1)));
        assert_eq!(trial.follow(s(71.0), true), Some(Verdict::GoBack));
    }

    #[test]
    fn the_time_waits_for_the_display() {
        let mut trial = trial();
        trial.shown(rate(120), Shown::Other, s(0.0));
        assert_eq!(trial.follow(s(8.0), false), Some(Verdict::Tell(10)));
        assert_eq!(trial.follow(s(17.5), true), Some(Verdict::Tell(1)));
        assert_eq!(trial.follow(s(18.0), true), Some(Verdict::GoBack));
    }

    #[test]
    fn it_asks_only_if_something_changed() {
        let keep = trial().shown(rate(120), Shown::Same, s(0.0));
        assert_eq!(keep, Some(Verdict::Keep));
        let refused = trial().shown(rate(120), Shown::Refused, s(0.0));
        assert_eq!(refused, Some(Verdict::GoBack));
        // This is what came out of an older one.
        assert_eq!(trial().shown(rate(60), Shown::Same, s(0.0)), None);
    }

    #[test]
    fn a_second_press_never_keeps_it() {
        let mut trial = trial();
        assert!(!trial.choose(rate(120)));
        trial.shown(rate(120), Shown::Other, s(0.0));
        assert!(!trial.choose(rate(120)));
        assert_eq!(trial.shown(rate(120), Shown::Same, s(1.0)), None);
        // Another choice that looks the same is still not what the user had.
        assert!(trial.choose(rate(119)));
        assert_eq!(trial.follow(s(30.0), true), None);
        assert_eq!(trial.shown(rate(119), Shown::Same, s(30.0)), None);
        assert_eq!(trial.follow(s(30.0), true), Some(Verdict::Tell(10)));
        assert_eq!(trial.old, rate(60));
    }
}
