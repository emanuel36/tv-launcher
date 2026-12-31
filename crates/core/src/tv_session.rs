//! When the launcher opens by itself on a TV, when that ends, and what has to be undone.

use std::collections::BTreeMap;
use std::time::Duration;

use serde::{Deserialize, Serialize};

/// How long a display may be gone without ending the session. It blinks when its mode changes.
const GONE: Duration = Duration::from_secs(10);
/// The launcher opens after this, even if the changes to the display did not end.
const SLOWEST: Duration = Duration::from_secs(15);

/// What the session is told each time.
#[derive(Debug, Default)]
pub struct Input {
    /// The first connected display where the launcher opens by itself.
    pub active: Option<String>,
    pub is_game_open: bool,
    pub event: Option<Happened>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Happened {
    /// The user closed the launcher.
    Exit,
    /// The user opened the launcher.
    Called,
    GameEnded,
    /// The changes that were asked for are done.
    Ready,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// Prepares the display with this id. What is already right does not change.
    Apply {
        id: String,
        /// Leaves the picture as it is, because of the game that is on it.
        only_sound: bool,
    },
    /// Shows the launcher.
    Open,
    /// Takes the launcher out of the way for now.
    Hide,
    /// Shows it again, if it was in front before.
    ShowAgain,
    /// Closes the launcher until the user, or another session, opens it.
    Close,
    /// Leaves everything as it was before `Apply`.
    Undo,
}

#[derive(Debug)]
struct Current {
    id: String,
    /// When the changes were asked for, if the launcher opens after them.
    opens: Option<Duration>,
    only_sound: bool,
    /// Since when the display is gone.
    gone: Option<Duration>,
    /// The launcher does not open by itself on it.
    by_hand: bool,
}

#[derive(Debug)]
pub struct TvSession {
    /// How long a display is there before the launcher opens on it.
    pub delay: Duration,
    /// The display that may start a session, and since when it is there.
    waiting: Option<(String, Duration)>,
    /// The user closed the launcher, so it stays closed while the display is there.
    has_exited: bool,
    /// Since when the display is gone after that, as it may only be blinking.
    gone: Option<Duration>,
    current: Option<Current>,
}

impl TvSession {
    pub fn new(delay: Duration) -> Self {
        Self {
            delay,
            waiting: None,
            has_exited: false,
            gone: None,
            current: None,
        }
    }

    /// Starts a session on a display where the launcher does not open by itself, as the user opened
    /// it there and chose a picture for it. Nothing else changes on it.
    pub fn start_by_hand(&mut self, id: &str) {
        (self.waiting, self.has_exited) = (None, false);
        self.current = Some(Current {
            id: id.to_owned(),
            opens: None,
            only_sound: false,
            gone: None,
            by_hand: true,
        });
    }

    /// The user turned the automatic start of the display of the session on.
    pub fn stop_being_by_hand(&mut self) {
        self.current.iter_mut().for_each(|it| it.by_hand = false);
    }

    /// Whether the session is on a display where the launcher does not open by itself.
    pub fn is_by_hand(&self) -> bool {
        self.current.as_ref().is_some_and(|current| current.by_hand)
    }

    /// The id of the display of the session, if there is one.
    pub fn display(&self) -> Option<&str> {
        self.current.as_ref().map(|current| current.id.as_str())
    }

    /// Whether something will happen just because time passes.
    pub fn is_waiting(&self) -> bool {
        match &self.current {
            Some(current) => current.opens.is_some() || current.gone.is_some(),
            None if self.has_exited => self.gone.is_some(),
            None => self.waiting.is_some(),
        }
    }

    /// Takes what is happening now. `now` is any clock that only moves forward.
    pub fn update(&mut self, now: Duration, input: Input) -> Vec<Action> {
        if input.event == Some(Happened::Exit) {
            self.has_exited = true;
            return self
                .current
                .take()
                .map(|_| Action::Undo)
                .into_iter()
                .collect();
        }
        match &mut self.current {
            Some(current) => {
                let (actions, is_over) = current.update(now, input);
                if is_over {
                    self.current = None;
                }
                actions
            }
            None => self.start(now, input).into_iter().collect(),
        }
    }

    fn start(&mut self, now: Duration, input: Input) -> Option<Action> {
        let Some(id) = input.active else {
            self.waiting = None;
            if self.has_exited {
                let gone = *self.gone.get_or_insert(now);
                self.has_exited = now.saturating_sub(gone) < GONE;
            }
            return None;
        };
        self.gone = None;
        self.waiting.take_if(|(waiting, _)| *waiting != id);
        let since = self.waiting.get_or_insert_with(|| (id.clone(), now)).1;
        let is_called = input.event == Some(Happened::Called);
        let is_due = !self.has_exited && now.saturating_sub(since) >= self.delay;
        if !is_called && !is_due {
            return None;
        }
        (self.waiting, self.has_exited) = (None, false);
        self.current = Some(Current {
            id: id.clone(),
            opens: (!is_called && !input.is_game_open).then_some(now),
            only_sound: input.is_game_open,
            gone: None,
            by_hand: false,
        });
        Some(Action::Apply {
            id,
            only_sound: input.is_game_open,
        })
    }
}

impl Current {
    /// Returns what to do, and whether the session is over.
    fn update(&mut self, now: Duration, input: Input) -> (Vec<Action>, bool) {
        if input.active.as_ref() != Some(&self.id) {
            // Another one is where the launcher opens by itself.
            let makes_way = self.by_hand && input.active.is_some();
            if makes_way && input.is_game_open {
                // Its picture stays until the game ends.
                return (Vec::new(), false);
            }
            if makes_way || self.gone.is_some() && input.event == Some(Happened::Called) {
                // The user goes on without this display, so the launcher stays.
                return (vec![Action::Undo], true);
            }
            let Some(gone) = self.gone else {
                self.gone = Some(now);
                let hides = (!self.by_hand).then_some(Action::Hide);
                return (hides.into_iter().collect(), false);
            };
            return match now.saturating_sub(gone) >= GONE {
                true if self.by_hand => (vec![Action::Undo], true),
                true => (vec![Action::Close, Action::Undo], true),
                false => (Vec::new(), false),
            };
        }
        let mut actions = Vec::new();
        let is_back = self.gone.take().is_some() && !input.is_game_open;
        let is_first = self.only_sound && !input.is_game_open;
        if is_first {
            // The launcher was never on this display.
            (self.only_sound, self.opens) = (false, Some(now));
        }
        // A display that comes back may have another mode.
        if is_first || is_back || input.event == Some(Happened::GameEnded) {
            actions.push(Action::Apply {
                id: self.id.clone(),
                only_sound: false,
            });
        }
        if is_back && !self.by_hand {
            actions.push(Action::ShowAgain);
        }
        let is_ready = |since: &mut Duration| {
            input.event == Some(Happened::Ready) || now.saturating_sub(*since) >= SLOWEST
        };
        if self.opens.take_if(is_ready).is_some() {
            actions.push(Action::Open);
        }
        (actions, false)
    }
}

/// What has to be undone after a session. It is kept on disk, as the program may end before.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Before {
    /// The output that had the sound. Only there while the session lasts.
    pub sound: Option<String>,
    /// Whether each display had HDR on. It can only be undone while the display is connected.
    pub hdr: BTreeMap<String, bool>,
    /// The last output with the sound that was not of a TV.
    pub desk_sound: Option<String>,
    /// The one before it, since the program started.
    #[serde(skip)]
    older_sound: Option<String>,
}

/// What to do about the HDR of a display after a session.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HdrUndo {
    /// It is as it was.
    Done,
    Set(bool),
    /// Windows does not tell how it is now.
    Later,
}

impl Before {
    /// Takes note of the output that has the sound now, without a session.
    pub fn saw_sound(&mut self, output: &str, is_of_tv: bool) {
        if !is_of_tv && self.sound.is_none() {
            let old = self.desk_sound.replace(output.to_owned());
            if self.desk_sound != old {
                self.older_sound = old;
            }
        }
    }

    /// The sound is about to move to the output of a TV. Windows may have moved it already, even
    /// long before the user chose this TV.
    pub fn start_sound(&mut self, output: &str) {
        if self.sound.is_none() {
            let is_other = |it: &&String| *it != output;
            let desk = self.desk_sound.as_ref().filter(is_other);
            self.sound = desk.or(self.older_sound.as_ref()).cloned();
        }
    }

    /// The HDR of a display is about to change.
    pub fn start_hdr(&mut self, display: &str, was_on: bool) {
        self.hdr.entry(display.to_owned()).or_insert(was_on);
    }

    /// The output to give the sound back to, unless the user moved it away from the TV.
    pub fn sound_to_restore(&self, changed_by_hand: bool) -> Option<&str> {
        self.sound.as_deref().filter(|_| !changed_by_hand)
    }

    /// Takes note of a try to give the sound back, and returns whether to try again. The output may
    /// be ready only later, such as a headset without a cable.
    pub fn end_sound(&mut self, is_back: bool, is_last: bool) -> bool {
        if is_back || is_last {
            self.sound = None;
        }
        self.sound.is_some()
    }

    /// What to do about the HDR of a display, by how it is now. `None` if nothing was changed.
    pub fn hdr_to_undo(&self, display: &str, is_on: Option<bool>) -> Option<HdrUndo> {
        let was_on = *self.hdr.get(display)?;
        Some(match is_on {
            None => HdrUndo::Later,
            Some(is_on) if is_on != was_on => HdrUndo::Set(was_on),
            Some(_) => HdrUndo::Done,
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    const TV: &str = "tv";

    fn s(seconds: f32) -> Duration {
        Duration::from_secs_f32(seconds)
    }

    /// Feeds a session and gathers what it answers.
    struct Play {
        session: TvSession,
        is_game_open: bool,
    }

    impl Play {
        fn new() -> Self {
            Self {
                session: TvSession::new(s(5.0)),
                is_game_open: false,
            }
        }

        fn at(&mut self, seconds: f32, is_there: bool, event: Option<Happened>) -> Vec<Action> {
            let input = Input {
                active: is_there.then(|| TV.to_owned()),
                is_game_open: self.is_game_open,
                event,
            };
            self.session.update(s(seconds), input)
        }

        /// A session that started at 5 s and showed the launcher at 6 s.
        fn started() -> Self {
            let mut play = Self::new();
            assert_eq!(play.at(0.0, true, None), []);
            assert_eq!(play.at(5.0, true, None), [apply(false)]);
            assert_eq!(play.at(6.0, true, Some(Happened::Ready)), [Action::Open]);
            play
        }
    }

    fn apply(only_sound: bool) -> Action {
        Action::Apply {
            id: TV.into(),
            only_sound,
        }
    }

    #[test]
    fn starts_after_the_delay() {
        let mut play = Play::new();
        assert_eq!(play.at(0.0, false, None), []);
        assert_eq!(play.at(10.0, true, None), []);
        assert_eq!(play.at(14.9, true, None), []);
        assert_eq!(play.at(15.0, true, None), [apply(false)]);
        // The launcher opens even if the changes never end.
        assert_eq!(play.at(29.9, true, None), []);
        assert_eq!(play.at(30.0, true, None), [Action::Open]);
        assert_eq!(play.at(31.0, true, Some(Happened::Ready)), []);
    }

    #[test]
    fn a_display_that_leaves_during_the_delay_starts_nothing() {
        let mut play = Play::new();
        play.at(0.0, true, None);
        play.at(4.0, false, None);
        assert_eq!(play.at(5.0, true, None), []);
        assert_eq!(play.at(9.9, true, None), []);
        assert_eq!(play.at(10.0, true, None), [apply(false)]);
    }

    #[test]
    fn a_game_that_was_open_keeps_its_picture() {
        let mut play = Play::new();
        play.is_game_open = true;
        play.at(0.0, true, None);
        assert_eq!(play.at(5.0, true, None), [apply(true)]);
        assert_eq!(play.at(6.0, true, Some(Happened::Ready)), []);
        assert_eq!(play.at(60.0, true, None), []);
        play.is_game_open = false;
        let ended = Some(Happened::GameEnded);
        assert_eq!(play.at(61.0, true, ended), [apply(false)]);
        assert_eq!(play.at(62.0, true, Some(Happened::Ready)), [Action::Open]);
    }

    #[test]
    fn a_game_that_ends_while_the_display_blinks_is_noticed() {
        let mut play = Play::new();
        play.is_game_open = true;
        play.at(0.0, true, None);
        play.at(5.0, true, None);
        play.at(10.0, false, None);
        play.is_game_open = false;
        play.at(11.0, false, Some(Happened::GameEnded));
        let back = [apply(false), Action::ShowAgain];
        assert_eq!(play.at(12.0, true, None), back);
        assert_eq!(play.at(13.0, true, Some(Happened::Ready)), [Action::Open]);
    }

    #[test]
    fn a_call_does_not_wait() {
        let mut play = Play::new();
        play.at(0.0, true, None);
        assert_eq!(play.at(1.0, true, Some(Happened::Called)), [apply(false)]);
        // Whoever called it already sees it.
        assert_eq!(play.at(2.0, true, Some(Happened::Ready)), []);
        assert_eq!(play.at(60.0, true, None), []);
        // On another display, a call starts nothing.
        assert_eq!(Play::new().at(1.0, false, Some(Happened::Called)), []);
    }

    #[test]
    fn repeats_the_changes_after_each_game() {
        let mut play = Play::started();
        let ended = Some(Happened::GameEnded);
        assert_eq!(play.at(100.0, true, ended), [apply(false)]);
        // The end of the game already shows the launcher.
        assert_eq!(play.at(101.0, true, Some(Happened::Ready)), []);
    }

    #[test]
    fn ends_after_the_display_leaves() {
        let mut play = Play::started();
        assert_eq!(play.at(20.0, false, None), [Action::Hide]);
        assert_eq!(play.at(29.9, false, None), []);
        let end = [Action::Close, Action::Undo];
        assert_eq!(play.at(30.0, false, None), end);
        assert_eq!(play.at(60.0, false, None), []);
        // When it is back, everything starts again.
        play.at(100.0, true, None);
        assert_eq!(play.at(105.0, true, None), [apply(false)]);
    }

    #[test]
    fn a_blink_does_not_end_nor_restart_it() {
        let mut play = Play::started();
        for start in [20.0, 40.0, 60.0] {
            assert_eq!(play.at(start, false, None), [Action::Hide]);
            assert_eq!(play.at(start + 9.9, false, None), []);
            // The display may be back with another mode.
            let back = [apply(false), Action::ShowAgain];
            assert_eq!(play.at(start + 9.95, true, None), back);
            assert_eq!(play.at(start + 19.0, true, None), []);
        }
    }

    #[test]
    fn a_blink_does_not_cover_a_game() {
        let mut play = Play::started();
        play.is_game_open = true;
        assert_eq!(play.at(20.0, false, None), [Action::Hide]);
        assert_eq!(play.at(25.0, true, None), []);
    }

    #[test]
    fn exit_lasts_until_the_display_leaves() {
        let mut play = Play::started();
        assert_eq!(play.at(20.0, true, Some(Happened::Exit)), [Action::Undo]);
        assert_eq!(play.at(3600.0, true, None), []);
        play.at(3601.0, false, None);
        play.at(3611.0, false, None);
        play.at(3612.0, true, None);
        assert_eq!(play.at(3617.0, true, None), [apply(false)]);
    }

    #[test]
    fn a_blink_after_exit_does_not_open_it_again() {
        let mut play = Play::started();
        play.at(20.0, true, Some(Happened::Exit));
        for start in [21.0, 40.0] {
            assert_eq!(play.at(start, false, None), []);
            assert_eq!(play.at(start + 5.0, false, None), []);
            assert_eq!(play.at(start + 6.0, true, None), []);
            assert_eq!(play.at(start + 18.0, true, None), []);
        }
    }

    #[test]
    fn a_call_after_the_display_left_keeps_the_launcher_open() {
        let mut play = Play::started();
        play.at(20.0, false, None);
        assert_eq!(play.at(25.0, false, Some(Happened::Called)), [Action::Undo]);
        assert_eq!(play.at(31.0, false, None), []);
        assert_eq!(play.session.display(), None);
    }

    #[test]
    fn the_end_of_a_game_during_a_blink_repeats_the_changes() {
        let mut play = Play::started();
        play.is_game_open = true;
        play.at(20.0, false, None);
        play.is_game_open = false;
        play.at(21.0, false, Some(Happened::GameEnded));
        let back = [apply(false), Action::ShowAgain];
        assert_eq!(play.at(22.0, true, None), back);
    }

    #[test]
    fn a_call_after_exit_starts_it_again() {
        let mut play = Play::started();
        play.at(20.0, true, Some(Happened::Exit));
        assert_eq!(play.at(30.0, true, Some(Happened::Called)), [apply(false)]);
    }

    /// A session on another display than the TV, that started at 10 s.
    fn by_hand() -> TvSession {
        let mut session = TvSession::new(s(5.0));
        session.start_by_hand("desk");
        session
    }

    fn input(active: &str) -> Input {
        Input {
            active: (!active.is_empty()).then(|| active.to_owned()),
            ..Input::default()
        }
    }

    #[test]
    fn a_session_by_hand_only_changes_the_picture() {
        let mut session = by_hand();
        assert_eq!(
            (session.display(), session.is_by_hand()),
            (Some("desk"), true)
        );
        assert_eq!(session.update(s(11.0), input("desk")), []);
        assert!(!session.is_waiting());
        // Its mode may make it blink, which does not move the launcher.
        assert_eq!(session.update(s(20.0), input("")), []);
        let apply = Action::Apply {
            id: "desk".into(),
            only_sound: false,
        };
        assert_eq!(session.update(s(22.0), input("desk")), [apply]);
        // It is gone, and the launcher is still wanted on the display that is left.
        assert_eq!(session.update(s(30.0), input("")), []);
        assert_eq!(session.update(s(39.0), input("")), []);
        assert_eq!(session.update(s(40.0), input("")), [Action::Undo]);
        assert_eq!(session.display(), None);
    }

    #[test]
    fn a_session_by_hand_ends_with_exit_or_for_a_tv() {
        let exit = Input {
            event: Some(Happened::Exit),
            ..input("desk")
        };
        assert_eq!(by_hand().update(s(11.0), exit), [Action::Undo]);
        let mut session = by_hand();
        assert_eq!(session.update(s(11.0), input(TV)), [Action::Undo]);
        assert_eq!(session.update(s(12.0), input(TV)), []);
        assert_eq!(session.update(s(17.0), input(TV)), [apply(false)]);
        assert!(!session.is_by_hand());
    }

    #[test]
    fn a_tv_does_not_disturb_a_game_on_another_display() {
        let mut session = by_hand();
        let playing = || Input {
            is_game_open: true,
            ..input(TV)
        };
        assert_eq!(session.update(s(11.0), playing()), []);
        assert_eq!(session.update(s(60.0), playing()), []);
        assert_eq!(session.update(s(61.0), input(TV)), [Action::Undo]);
        assert_eq!(session.display(), None);
    }

    #[test]
    fn a_session_by_hand_may_become_one_of_a_tv() {
        let mut session = by_hand();
        session.stop_being_by_hand();
        assert_eq!(
            (session.display(), session.is_by_hand()),
            (Some("desk"), false)
        );
        assert_eq!(session.update(s(11.0), input("")), [Action::Hide]);
        assert_eq!(
            session.update(s(21.0), input("")),
            [Action::Close, Action::Undo]
        );
    }

    #[test]
    fn windows_moving_the_sound_first_does_not_matter() {
        let mut before = Before::default();
        before.saw_sound("headset", false);
        before.saw_sound("tv", true);
        before.start_sound("tv");
        assert_eq!(before.sound_to_restore(false), Some("headset"));
    }

    #[test]
    fn two_crashes_keep_the_first_sound() {
        let mut before = Before::default();
        before.saw_sound("headset", false);
        before.start_sound("tv");
        for now in ["tv", "other"] {
            let text = serde_json::to_string(&before).unwrap();
            before = serde_json::from_str(&text).unwrap();
            before.saw_sound(now, now == "tv");
            before.start_sound("tv");
        }
        assert_eq!(before.sound_to_restore(false), Some("headset"));
    }

    #[test]
    fn a_sound_changed_by_hand_stays() {
        let mut before = Before::default();
        before.saw_sound("headset", false);
        before.start_sound("tv");
        assert_eq!(before.sound_to_restore(true), None);
    }

    #[test]
    fn keeps_the_first_hdr_of_each_display() {
        let mut before = Before::default();
        before.start_hdr("a", false);
        before.start_hdr("a", true);
        before.start_hdr("b", false);
        assert_eq!(before.hdr.get("a"), Some(&false));
        assert_eq!(before.hdr.len(), 2);
    }

    #[test]
    fn a_tv_that_had_the_sound_before_is_not_the_desk() {
        let mut before = Before::default();
        before.saw_sound("headset", false);
        // The TV was on for a while, and was not chosen yet.
        before.saw_sound("tv", false);
        before.saw_sound("tv", false);
        before.start_sound("tv");
        assert_eq!(before.sound_to_restore(false), Some("headset"));
        // With nothing else known, there is nothing to give back.
        let mut before = Before::default();
        before.saw_sound("tv", false);
        before.start_sound("tv");
        assert_eq!(before.sound_to_restore(false), None);
    }

    #[test]
    fn the_sound_waits_for_its_output() {
        let mut before = Before::default();
        before.saw_sound("headset", false);
        before.start_sound("tv");
        assert!(before.end_sound(false, false));
        assert_eq!(before.sound_to_restore(false), Some("headset"));
        assert!(!before.end_sound(true, false));
        assert_eq!(before.sound_to_restore(false), None);
        // It does not wait for ever.
        before.start_sound("tv");
        assert!(!before.end_sound(false, true));
        assert_eq!(before.sound_to_restore(false), None);
    }

    #[test]
    fn hdr_waits_until_windows_tells_how_it_is() {
        let mut before = Before::default();
        assert_eq!(before.hdr_to_undo("tv", Some(true)), None);
        before.start_hdr("tv", false);
        assert_eq!(before.hdr_to_undo("tv", None), Some(HdrUndo::Later));
        assert_eq!(
            before.hdr_to_undo("tv", Some(true)),
            Some(HdrUndo::Set(false))
        );
        assert_eq!(before.hdr_to_undo("tv", Some(false)), Some(HdrUndo::Done));
    }
}
