//! The TV session in the main loop: opens and closes the interface with it.

use std::io;
use std::sync::mpsc::{Sender, channel};
use std::time::Duration;

use tv_core::displays::{Abilities, Display, Picture};
use tv_core::game::ToUi;
use tv_core::mouse_away::MouseAway;
use tv_core::settings::Settings;
use tv_core::trial::{Shown, Trial, Verdict};
use tv_core::tv_session::{Action, Happened, Input, TvSession};

use super::{Event, Launcher, Options, SETTINGS};
use crate::foreground::{Asked, corner_of, fill_screen, foreground, is_full_screen, minimize};
use crate::settings_file::{SettingsFile, Unsaved};
use crate::system;
use crate::tv::{self, News, Order};

/// How long to wait for everything to be undone before the program ends.
const UNDO: Duration = Duration::from_secs(5);
/// How often to try to save the settings again.
const SAVE_AGAIN: Duration = Duration::from_secs(10);

/// How long the pointer does not count after the interface or the display changes.
const POINTER: Duration = Duration::from_secs(2);

/// Decides when to tell Windows that someone is using the controller.
#[derive(Debug, Default)]
pub(super) struct Awake(Option<Duration>);

impl Awake {
    const EVERY: Duration = Duration::from_secs(30);

    pub fn update(&mut self, now: Duration, in_use: bool) -> bool {
        let is_recent = self
            .0
            .is_some_and(|last| now.saturating_sub(last) < Self::EVERY);
        let tells = in_use && !is_recent;
        if tells {
            self.0 = Some(now);
        }
        tells
    }
}

pub(super) struct Tv {
    pub orders: Sender<Order>,
    pub session: TvSession,
    file: SettingsFile,
    pub settings: Settings,
    unsaved: Unsaved,
    /// When to try to save them again.
    next_save: Duration,
    active: Vec<Display>,
    /// A new picture that the user has not said to be good yet.
    trial: Option<Trial>,
    mouse: MouseAway,
    /// The mouse minimized the interface, so any button brings it back.
    pub is_away: bool,
    /// The interface was in front when its display left.
    was_in_front: bool,
    /// Until when the PC counts as just awake.
    woken_until: Duration,
}

impl Tv {
    pub fn start(options: &Options, sender: Sender<Event>) -> Self {
        let file = SettingsFile::new(options.data.join(SETTINGS));
        let settings = file.read();
        // The thread tells of them later, and the interface may open before.
        let active = tv::visible(options.display.as_ref()).unwrap_or_default();
        let orders = tv::start(
            tv::Options {
                settings: file.clone(),
                before: options.data.join("session.json"),
                fake: options.display.clone(),
                mode: options.mode,
            },
            move |news| {
                let _ = sender.send(Event::Tv(news));
            },
        );
        let mut tv = Self {
            orders,
            session: TvSession::new(Duration::ZERO),
            file,
            settings,
            unsaved: Unsaved::default(),
            next_save: Duration::ZERO,
            active: Vec::new(),
            trial: None,
            mouse: MouseAway::default(),
            is_away: false,
            was_in_front: false,
            woken_until: Duration::ZERO,
        };
        tv.meet(active.into_iter().map(|screen| screen.display).collect());
        tv
    }

    /// Takes the displays that are in use, and remembers the new ones.
    fn meet(&mut self, active: Vec<Display>) {
        let new = active.clone();
        // If they cannot be saved now, they are later.
        let _ = self.change(move |settings| {
            for display in &new {
                settings.meet(display);
            }
        });
        self.active = active;
    }

    /// Changes the settings. If they cannot be saved now, the change is good at once and is saved
    /// later.
    pub fn change(&mut self, change: impl Fn(&mut Settings) + 'static) -> io::Result<()> {
        self.unsaved.add(change);
        self.save()
    }

    fn save(&mut self) -> io::Result<()> {
        let outcome = self.unsaved.save(&self.file, &mut self.settings);
        self.session.delay = Duration::from_secs(self.settings.delay_seconds.into());
        outcome
    }

    /// Another way to the same file, for other threads.
    pub fn file(&self) -> SettingsFile {
        self.file.clone()
    }

    /// What the displays that are in use can show.
    pub fn connected(&self) -> Vec<Abilities> {
        self.active.iter().map(|it| it.can.clone()).collect()
    }

    /// Whether there is a new picture to follow.
    pub fn is_trying(&self) -> bool {
        self.trial.is_some()
    }

    /// The display of the launcher.
    pub fn chosen(&self) -> Option<&Display> {
        let is_by_hand = self.session.is_by_hand();
        chosen(
            &self.active,
            &self.settings,
            self.session.display(),
            is_by_hand,
        )
    }
}

/// The display of the session, or the first one where the launcher opens by itself, which comes
/// before one where the user opened it.
fn chosen<'a>(
    active: &'a [Display],
    settings: &Settings,
    session: Option<&str>,
    is_by_hand: bool,
) -> Option<&'a Display> {
    let of_session = active.iter().find(|it| Some(it.id.as_str()) == session);
    let auto = active.iter().find(|it| settings.is_auto(&it.id));
    match is_by_hand {
        true => auto.or(of_session),
        false => of_session.or(auto),
    }
}

impl Launcher {
    /// Saves the changes that could not be saved before, and tells of a file that had an error.
    pub(super) fn follow_settings(&mut self) {
        if !self.tv.unsaved.is_empty() && self.now() >= self.tv.next_save {
            self.tv.next_save = self.now() + SAVE_AGAIN;
            if self.tv.save().is_ok() {
                self.log("the settings are saved now");
                // They may be others, if the file could not be read when the program started.
                self.send_settings();
                self.send_games();
            }
        }
        if self.ui.is_some() && self.tv.file.was_put_aside() {
            self.log("the settings had an error, and the file is now settings.broken");
            self.send(&ToUi::SettingsLost);
        }
    }

    pub(super) fn hear_tv(&mut self, news: News) {
        if !matches!(news, News::Note(_)) {
            self.ignore_mouse();
        }
        match news {
            News::Note(text) => self.log(format!("tv: {text}")),
            News::Ready => {
                self.follow_tv(Some(Happened::Ready));
                self.fill_screen();
            }
            News::Shown(picture, shown) => {
                self.fill_screen();
                self.hear_shown(picture, shown);
            }
            News::Asked => {
                self.log("Windows may end");
                self.is_ending = true;
            }
            News::Kept => {
                self.log("Windows goes on");
                self.is_ending = false;
            }
            News::Woke => self.wake_up(),
            // The main loop takes it, as it ends the program.
            News::Ending(_) => {}
            News::Displays(displays) => {
                self.tv.meet(displays);
                let has_chosen = self.tv.chosen().is_some();
                let count = self.tv.active.len();
                self.log(format!("{count} displays, with a chosen one: {has_chosen}"));
                self.send_settings();
                self.follow_tv(None);
                self.apply_after_waking();
                self.fill_screen();
            }
        }
    }

    /// A TV that wakes up may come back with another mode, or not be ready the first time.
    fn apply_after_waking(&mut self) {
        if self.now() < self.tv.woken_until {
            self.apply_again();
        }
    }

    /// Prepares the display of the session again, if there is one.
    pub(super) fn apply_again(&mut self) {
        if let Some(id) = self.tv.session.display().map(str::to_owned) {
            let only_sound = self.current.is_some();
            let _ = self.tv.orders.send(Order::Apply { id, only_sound });
        }
    }

    /// The PC slept, so the controllers are found again. The displays come later.
    fn wake_up(&mut self) {
        self.log("the PC woke up");
        self.next_search = Duration::ZERO;
        self.tv.woken_until = self.now() + tv::EARLY;
        if self.was_in_front {
            self.come(Asked::ByItself);
        }
    }

    /// The interface does not always follow a change of size by itself.
    fn fill_screen(&mut self) {
        if let Some(window) = self.ui_window()
            && fill_screen(window)
        {
            self.log("the interface has the size of the screen again");
        }
    }

    /// Lets the session know what happened, or that time passed, and does what it decides.
    pub(super) fn follow_tv(&mut self, event: Option<Happened>) {
        let input = Input {
            active: self.tv.chosen().map(|display| display.id.clone()),
            is_game_open: self.current.is_some(),
            event,
        };
        for action in self.tv.session.update(self.now(), input) {
            self.log(format!("tv: {action:?}"));
            match action {
                Action::Apply { id, only_sound } => {
                    let _ = self.tv.orders.send(Order::Apply { id, only_sound });
                }
                Action::Undo => {
                    if self.tv.trial.take().is_some() {
                        self.send(&ToUi::Trial(0));
                    }
                    let _ = self.tv.orders.send(Order::Undo(channel().0));
                }
                Action::Open => self.open_on_tv(),
                Action::ShowAgain => {
                    if self.tv.was_in_front {
                        self.come(Asked::ByItself);
                    }
                }
                Action::Hide => {
                    let window = self.ui_window();
                    // It may still be on its way to the front.
                    self.tv.was_in_front = self.tries > 0 || window == Some(foreground());
                    self.tries = 0;
                    if let Some(window) = window {
                        minimize(window);
                    }
                }
                Action::Close => self.close_ui(),
            }
        }
        // After the end of the last session, if its display is gone.
        if event == Some(Happened::Called) {
            self.start_by_hand();
        }
    }

    /// The display where the interface is, or where it opens.
    fn here(&self) -> Option<&Display> {
        let corner = self.ui_window().map(corner_of);
        let at = |place| self.tv.active.iter().find(|it| Some(it.position) == place);
        // Windows puts the main one there.
        at(corner)
            .or_else(|| self.tv.chosen())
            .or_else(|| at(Some((0, 0))))
    }

    /// The user opens the launcher on a display where it does not open by itself, but which may
    /// have a picture of its own.
    fn start_by_hand(&mut self) {
        let has_session = self.tv.session.display().is_some();
        if self.current.is_some() || has_session || self.tv.chosen().is_some() {
            return;
        }
        let ids = self.here().map(|display| display.id.clone());
        let wants = |id: &String| self.tv.settings.picture(id) != Picture::default();
        if let Some(id) = ids.filter(wants) {
            self.log("the picture that was chosen for this display");
            self.tv.session.start_by_hand(&id);
            let _ = self.tv.orders.send(Order::Apply {
                id,
                only_sound: false,
            });
        }
    }

    /// Shows a picture that the user chose, if the interface is on that display, and otherwise
    /// only saves it.
    pub(super) fn choose_picture(&mut self, id: String, picture: Picture) {
        self.log(format!("a picture was chosen: {picture:?}"));
        if self.current.is_some() {
            // The interface did not know of the game yet.
            return self.send(&ToUi::PictureRefused);
        }
        let is_here = |here: &Display| here.id == id && !here.can.modes.is_empty();
        // The session is of the display that the launcher prepared, which may be another one.
        let session = self.tv.session.display();
        let is_of_other = session.is_some_and(|display| display != id);
        if is_of_other || !self.here().is_some_and(is_here) {
            return self.save_picture(id, picture);
        }
        let is_new = match &mut self.tv.trial {
            // The second press of the same button is not an answer.
            Some(trial) if trial.id == id => trial.choose(picture),
            _ => {
                self.end_trial();
                let old = self.tv.settings.picture(&id);
                self.tv.trial = Some(Trial::new(id.clone(), old, picture));
                true
            }
        };
        if !is_new {
            return;
        }
        if self.tv.session.display().is_none() {
            self.tv.session.start_by_hand(&id);
            if self.tv.settings.is_auto(&id) {
                self.tv.session.stop_being_by_hand();
            }
        }
        let _ = self.tv.orders.send(Order::Show { id, picture });
    }

    fn save_picture(&mut self, id: String, picture: Picture) {
        self.change(move |settings| {
            let known = settings.displays.iter_mut().find(|it| it.id == id);
            known.into_iter().for_each(|it| it.picture = picture);
        });
        self.send_settings();
    }

    fn hear_shown(&mut self, picture: Picture, shown: Shown) {
        let now = self.now();
        let trial = self.tv.trial.as_mut();
        match trial.and_then(|trial| trial.shown(picture, shown, now)) {
            Some(Verdict::Keep) => self.save_trial(),
            Some(Verdict::GoBack) => {
                self.end_trial();
                self.send(&ToUi::PictureRefused);
            }
            Some(Verdict::Tell(_)) | None => {}
        }
    }

    fn save_trial(&mut self) {
        if let Some(trial) = self.tv.trial.take() {
            self.save_picture(trial.id, trial.new);
        }
    }

    /// The user said whether the new picture is good.
    pub(super) fn keep_picture(&mut self, is_good: bool) {
        self.log(format!("the new picture is good: {is_good}"));
        // The answer may be about the one before this.
        if is_good && self.tv.trial.as_ref().is_some_and(Trial::is_there) {
            return self.save_trial();
        }
        self.end_trial();
        self.send_settings();
    }

    /// Puts back the picture that is saved.
    pub(super) fn end_trial(&mut self) {
        if let Some(Trial { id, old, .. }) = self.tv.trial.take() {
            let _ = self.tv.orders.send(Order::GoBack { id, picture: old });
            self.send(&ToUi::Trial(0));
        }
    }

    /// Tells how long the new picture stays, and puts the old one back after that.
    pub(super) fn follow_trial(&mut self) {
        let now = self.now();
        let Some(trial) = &mut self.tv.trial else {
            return;
        };
        let is_there = self.tv.active.iter().any(|it| it.id == trial.id);
        match trial.follow(now, is_there) {
            Some(Verdict::Tell(left)) => self.send(&ToUi::Trial(left)),
            Some(Verdict::GoBack) => {
                self.log("no answer about the new picture");
                self.end_trial();
            }
            Some(Verdict::Keep) | None => {}
        }
    }

    /// Windows may move the pointer by itself now.
    pub(super) fn ignore_mouse(&mut self) {
        self.tv.mouse.ignore_until(self.now() + POINTER);
    }

    /// The controller is in use.
    pub(super) fn use_controller(&mut self) {
        self.tv.mouse.use_controller(self.now());
    }

    /// The interface is in front now. If this program did not bring it, a click did.
    pub(super) fn arrive(&mut self) {
        self.ignore_mouse();
        if !std::mem::take(&mut self.is_called) {
            self.come_by_mouse();
        }
    }

    /// Whoever wants the interface used the mouse for that.
    pub(super) fn come_by_mouse(&mut self) {
        self.tv.mouse.wait_for_controller();
    }

    /// Shows it to them.
    pub(super) fn show_by_mouse(&mut self) {
        self.come_by_mouse();
        self.show();
    }

    /// Takes the interface out of the way of whoever uses the mouse.
    pub(super) fn follow_mouse(&mut self, in_front: bool) {
        let is_wanted = in_front && self.tv.settings.mouse && self.current.is_none();
        let Some(pointer) = system::pointer().filter(|_| is_wanted) else {
            return;
        };
        if self.tv.mouse.update(self.now(), pointer)
            && let Some(window) = self.ui_window()
        {
            self.log("the mouse moved, so the interface makes way");
            minimize(window);
            (self.tv.is_away, self.tries) = (true, 0);
        }
    }

    /// A button is down. After the mouse, it brings the interface back, but not over a program that
    /// may be using the controller.
    pub(super) fn come_after_mouse(&mut self) {
        if self.tv.is_away && !is_full_screen(foreground()) {
            self.tv.is_away = false;
            self.log("a button, so the interface is back");
            self.come(Asked::ByUser);
        }
    }

    fn open_on_tv(&mut self) {
        let place = self.tv.chosen().map(|display| display.position);
        let is_there = self
            .ui_window()
            .is_some_and(|window| Some(corner_of(window)) == place);
        if self.ui.is_some() && !is_there {
            self.end_trial();
            self.close_ui();
        }
        self.has_exited = false;
        // Nobody asked for it with the mouse this time.
        self.tv.mouse = MouseAway::default();
        if !self.may_open() {
            return;
        }
        if self.ui.is_some() {
            self.come(Asked::ByItself);
        } else {
            self.asked = Asked::ByItself;
            if let Err(error) = self.open_ui() {
                self.log(format!("error: {error}"));
            }
        }
    }

    /// Closes the interface, which only opens again when called or with another session.
    pub(super) fn close_ui(&mut self) {
        self.has_exited = true;
        self.tv.is_away = false;
        (self.ui, self.release, self.tries) = (None, None, 0);
        (self.is_watched, self.is_covering) = (false, false);
        // What follows undoes it.
        self.tv.trial = None;
    }

    /// Leaves the displays and the sound as they were, before the program ends.
    pub(super) fn undo_tv(&mut self) {
        let (done, undone) = channel();
        // Even without a session, as the end of the last one may still be going on.
        if self.tv.orders.send(Order::Undo(done)).is_ok() {
            let is_undone = undone.recv_timeout(UNDO).is_ok();
            self.log(format!("tv: undone before leaving: {is_undone}"));
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_session_outlives_its_setting() {
        let display = |id: &str| Display {
            id: id.into(),
            name: id.into(),
            ..Display::default()
        };
        let active = [display("monitor"), display("tv"), display("other")];
        let mut settings = Settings::default();
        active.iter().for_each(|it| _ = settings.meet(it));
        let id = |settings: &Settings, session| {
            chosen(&active, settings, session, false).map(|it| it.id.as_str())
        };
        settings
            .displays
            .iter_mut()
            .for_each(|it| it.auto = it.id == "other");
        assert_eq!(id(&settings, None), Some("other"));
        // The user turned it off on the TV that shows the launcher.
        assert_eq!(id(&settings, Some("tv")), Some("tv"));
        // It was opened there by hand, so the other one comes first.
        let by_hand = chosen(&active, &settings, Some("monitor"), true);
        assert_eq!(by_hand.map(|it| it.id.as_str()), Some("other"));
        settings.displays.iter_mut().for_each(|it| it.auto = false);
        assert_eq!(id(&settings, Some("tv")), Some("tv"));
        assert_eq!(id(&settings, None), None);
        let by_hand = chosen(&active, &settings, Some("monitor"), true);
        assert_eq!(by_hand.map(|it| it.id.as_str()), Some("monitor"));
        // It is not connected any more.
        assert_eq!(id(&settings, Some("gone")), None);
    }

    #[test]
    fn keeps_the_screen_on_every_30_seconds() {
        let mut awake = Awake::default();
        let mut at = |seconds, in_use| awake.update(Duration::from_secs(seconds), in_use);
        assert!(!at(0, false));
        assert!(at(1, true));
        assert!(!at(30, true));
        assert!(!at(31, false));
        assert!(at(32, true));
    }
}
