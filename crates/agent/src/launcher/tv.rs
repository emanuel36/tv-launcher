//! The TV session in the main loop: opens and closes the interface with it.

use std::io;
use std::sync::mpsc::{Sender, channel};
use std::time::Duration;

use tv_core::displays::Display;
use tv_core::game::ToUi;
use tv_core::mouse_away::MouseAway;
use tv_core::settings::Settings;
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

    /// The ids of the displays that are in use.
    pub fn connected(&self) -> Vec<String> {
        self.active.iter().map(|it| it.id.clone()).collect()
    }

    /// The display of the launcher.
    pub fn chosen(&self) -> Option<&Display> {
        chosen(&self.active, &self.settings, self.session.display())
    }
}

/// The display of the session, or the first one where the launcher opens by itself.
fn chosen<'a>(
    active: &'a [Display],
    settings: &Settings,
    session: Option<&str>,
) -> Option<&'a Display> {
    let of_session = active.iter().find(|it| Some(it.id.as_str()) == session);
    of_session.or_else(|| active.iter().find(|it| settings.is_auto(&it.id)))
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
        if self.now() >= self.tv.woken_until {
            return;
        }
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
            position: (0, 0),
            is_virtual: false,
        };
        let active = [display("monitor"), display("tv"), display("other")];
        let mut settings = Settings::default();
        active.iter().for_each(|it| _ = settings.meet(it));
        let id = |settings: &Settings, session| {
            chosen(&active, settings, session).map(|it| it.id.as_str())
        };
        settings
            .displays
            .iter_mut()
            .for_each(|it| it.auto = it.id == "other");
        assert_eq!(id(&settings, None), Some("other"));
        // The user turned it off on the TV that shows the launcher.
        assert_eq!(id(&settings, Some("tv")), Some("tv"));
        settings.displays.iter_mut().for_each(|it| it.auto = false);
        assert_eq!(id(&settings, Some("tv")), Some("tv"));
        assert_eq!(id(&settings, None), None);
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
