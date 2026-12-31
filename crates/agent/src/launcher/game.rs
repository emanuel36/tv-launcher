//! The game of the moment: opens it, follows it and closes it.

use std::io::{self, ErrorKind};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::thread::{self, sleep};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use tv_core::game::{Launch, Status, ToUi};
use tv_core::session::{Change, GRACE, Play, Window};
use tv_core::tv_session::Happened;
use windows::Win32::Foundation::HWND;

use super::{Event, Launcher, Outcome, READ, log_name};
use crate::closing::{self, Closing};
use crate::foreground::{
    Asked, foreground, is_of, keep_above, main_window, process_of, size_on_screen,
};
use crate::processes::{pids_in_folder, real_path};
use crate::system;

/// How often the processes of the game are listed while it opens or closes, and otherwise.
const WATCH_CLOSELY: Duration = Duration::from_millis(500);
const WATCH_RUNNING: Duration = Duration::from_secs(1);
/// How long a game has to take the front before it is said to be running.
const HAND_OVER: Duration = Duration::from_secs(1);
/// Smaller windows of a game are not shown to the user.
const SMALLEST: i32 = 200;

/// The game that was asked for.
pub(super) struct Current {
    pub id: String,
    folder: PathBuf,
    /// When it showed its window.
    pub since: Option<Duration>,
}

/// A window of the game that gets the front once no button is held, so that the game does not
/// receive the one that chose it.
pub(super) struct Release {
    window: isize,
    since: Duration,
}

impl Release {
    /// A button that is stuck, or held on purpose, does not keep the game away.
    const LONGEST: Duration = Duration::from_millis(500);

    fn ready(&self, now: Duration, all_released: bool) -> bool {
        all_released || now.saturating_sub(self.since) >= Self::LONGEST
    }
}

/// Keeps the art on the screen while a game that just opened changes from one window to another.
pub(super) struct Splash {
    appeared: Duration,
    /// Since when there is no window.
    gap: Option<Duration>,
}

impl Splash {
    const OPENING: Duration = Duration::from_secs(30);
    const LONGEST: Duration = Duration::from_secs(3);

    fn new(appeared: Duration) -> Self {
        Self {
            appeared,
            gap: None,
        }
    }

    /// The interface left the front, or the user called it, so the art no longer waits for a
    /// window.
    pub fn forget_gap(&mut self) {
        self.gap = None;
    }

    /// Whether to wait before showing the main screen, with the interface already in front.
    fn hides_home(&mut self, now: Duration, alive: bool, has_window: bool) -> bool {
        if !alive || has_window || now.saturating_sub(self.appeared) >= Self::OPENING {
            return false;
        }
        now.saturating_sub(*self.gap.get_or_insert(now)) < Self::LONGEST
    }
}

impl Launcher {
    pub(super) fn open(&mut self, id: &str) {
        let Some(game) = self.game(id) else {
            // The interface already shows it opening.
            self.send_status();
            return;
        };
        match self.session.play(self.now(), id) {
            Play::Open => {
                self.log(format!("open {}", log_name(id)));
                self.current = Some(Current {
                    id: id.to_owned(),
                    folder: real_path(&game.folder),
                    since: None,
                });
                self.next_watch = self.now();
                self.is_watched = true;
                match game.launch {
                    Launch::Steam(app) => {
                        let address = format!("steam://rungameid/{app}");
                        if let Err(error) = self.open_steam(&address) {
                            self.fail_to_open(error.raw_os_error());
                        }
                    }
                    Launch::Program(program) => {
                        let (id, sender) = (game.id, self.sender.clone());
                        thread::spawn(move || {
                            let error = system::open_program(&program).err();
                            let code = error.map(|error| error.code().0);
                            let _ = sender.send(Event::Opened(id, code));
                        });
                    }
                }
            }
            Play::ShowGame => {
                self.closing = None;
                let pids = self.game_pids().unwrap_or_default();
                if let Some(window) = main_window(&pids) {
                    self.give_front_later(window);
                }
            }
            Play::Busy => {}
        }
        self.send_status();
    }

    /// The game of the moment could not be opened, so the interface says so at once.
    pub(super) fn fail_to_open(&mut self, code: Option<i32>) {
        self.log(format!("it cannot be opened: {code:?}"));
        self.session.give_up();
        self.send_status();
        self.come_soon(Asked::ByItself);
    }

    /// Opens an address of Steam, which starts first if it is closed.
    pub(super) fn open_steam(&self, address: &str) -> io::Result<()> {
        let steam = self.options.steam.as_ref().ok_or(ErrorKind::NotFound)?;
        Command::new(steam.join("steam.exe"))
            .args(["-silent", address])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        Ok(())
    }

    /// The processes of the game, or `None` if Windows cannot tell now.
    pub(super) fn game_pids(&self) -> Option<Vec<u32>> {
        pids_in_folder(&self.current.as_ref()?.folder).ok()
    }

    fn give_front_later(&mut self, window: HWND) {
        self.release = Some(Release {
            window: window.0 as isize,
            since: self.now(),
        });
    }

    /// Gives the front to the game that the user went back to.
    pub(super) fn give_front(&mut self) {
        let (now, all_released) = (self.now(), self.pads.all_released());
        if let Some(release) = self
            .release
            .take_if(|release| release.ready(now, all_released))
        {
            self.log("the front goes to the game");
            self.send(&ToUi::Front(release.window));
        }
    }

    /// Keeps the opening screen above the windows of Steam, for as long as it should.
    pub(super) fn update_cover(&mut self) {
        let is_opening = self.is_watched && matches!(self.session.status(), Status::Opening(_));
        if !is_opening && !self.is_covering {
            return;
        }
        let front = foreground();
        let is_other = !front.is_invalid() && !self.is_ui_in_front();
        let other = is_other.then_some(front.0 as isize);
        let covers = self.cover.update(self.now(), is_opening, other);
        if covers != self.is_covering
            && let Some(window) = self.ui_window()
        {
            keep_above(window, covers);
            self.is_covering = covers;
            self.log(format!("above other windows: {covers}"));
        }
    }

    /// Asks the running game to close, to open the game `next` after it if there is one.
    pub(super) fn close(&mut self, next: Option<String>) {
        if self.session.close(self.now(), next.clone()) {
            let pids = self.game_pids().unwrap_or_default();
            self.closing = Some(Closing::ask(&pids));
            self.next_watch = self.now() + WATCH_CLOSELY;
            self.log("the game was asked to close");
        } else if let (Status::Idle, Some(next)) = (self.session.status(), next) {
            // It closed by itself just before.
            return self.open(&next);
        }
        self.send_status();
    }

    /// Ends the game that did not close.
    pub(super) fn force_close(&mut self) {
        if let (Status::Stuck(..), Some(game)) = (self.session.status(), &self.current) {
            let ended = closing::force(&game.folder);
            self.log(format!("the game was forced to close: {ended:?}"));
            match ended {
                Ok(()) => self.session.keep_waiting(self.now()),
                Err(closing::Denied) => self.session.deny(),
            }
            self.next_watch = self.now();
        }
        self.send_status();
    }

    /// Looks at the game that opens, runs or closes.
    pub(super) fn watch(&mut self) -> Outcome<()> {
        let is_calm = matches!(self.session.status(), Status::Running(_));
        self.next_watch = self.now()
            + if is_calm {
                WATCH_RUNNING
            } else {
                WATCH_CLOSELY
            };
        let Some(pids) = self.game_pids() else {
            return Ok(());
        };
        let window = main_window(&pids);
        let seen = window.map_or(Window::None, kind);
        match self.session.update(self.now(), !pids.is_empty(), seen) {
            None => {
                self.show_home(window.filter(|_| seen != Window::None), &pids);
                self.check_closing(&pids);
            }
            Some(Change::Appeared) => {
                let now = self.now();
                if let Some(current) = &mut self.current {
                    current.since = Some(now);
                }
                self.splash = Some(Splash::new(now));
                self.log(format!("the game appeared with a window: {seen:?}"));
                // From now on, the front and what is above belong to the game.
                self.tries = 0;
                self.update_cover();
                if let Some(window) = window {
                    self.hand_over(window, &pids);
                }
                self.send_status();
            }
            Some(Change::TimedOut) => {
                self.log("the game did not appear");
                self.update_cover();
                self.send_status();
                // What Steam asks may be in front, where the controller cannot answer it.
                self.come(Asked::ByItself);
            }
            Some(Change::Ended) => self.finish()?,
        }
        Ok(())
    }

    /// Shows the main screen once the interface is back in front of a running game, and not only
    /// when it is sure that the game ended.
    fn show_home(&mut self, window: Option<HWND>, pids: &[u32]) {
        if !self.is_back {
            return;
        }
        let now = self.now();
        let has_waited = self.splash.as_ref().is_some_and(|it| it.gap.is_some());
        if self
            .splash
            .as_mut()
            .is_some_and(|it| it.hides_home(now, !pids.is_empty(), window.is_some()))
        {
            self.next_watch = now + WATCH_CLOSELY;
            return;
        }
        self.is_back = false;
        if let Some(splash) = &mut self.splash {
            splash.forget_gap();
        }
        match window {
            // The window that the art was waiting for.
            Some(window) if has_waited => self.hand_over(window, pids),
            _ => self.send_status(),
        }
    }

    /// Sees whether the game that was asked to close asks something, or takes too long. It may also
    /// ask late, or the user may go back to it without the launcher.
    fn check_closing(&mut self, pids: &[u32]) {
        let is_asked = matches!(
            self.session.status(),
            Status::Closing(_) | Status::Stuck(..)
        );
        // Without processes it is closed, and the session only waits to be sure.
        if pids.is_empty() || !is_asked {
            return;
        }
        let Some(closing) = &self.closing else { return };
        let (question, is_frozen) = (closing.question(pids), closing.is_frozen());
        let is_in_front = pids.contains(&process_of(foreground()));
        if question.is_some() || is_in_front {
            self.log(format!("the game asks something, in front: {is_in_front}"));
            self.closing = None;
            self.session.asked(self.now());
            self.send_status();
            if let Some(question) = question.filter(|_| !is_in_front) {
                self.give_front_later(question);
            }
        } else if self.session.check_stuck(self.now(), is_frozen) {
            self.log(format!("the game did not close, frozen: {is_frozen}"));
            self.send_status();
        }
    }

    /// Lets the game take the front from the interface, which is the one allowed to give it.
    fn hand_over(&mut self, window: HWND, pids: &[u32]) {
        let has_front = || is_of(foreground(), pids);
        let by_itself = has_front();
        if !by_itself && self.ui.is_some() {
            self.send(&ToUi::Front(window.0 as isize));
            let start = Instant::now();
            while !has_front() && start.elapsed() < HAND_OVER {
                sleep(READ);
            }
        }
        self.log(format!(
            "the game is in front: {}, by itself: {by_itself}",
            has_front()
        ));
    }

    /// The game closed, so the interface comes back, or goes on to the next game.
    fn finish(&mut self) -> Outcome<()> {
        let Some(game) = self.current.take() else {
            return Ok(());
        };
        (self.closing, self.release, self.splash) = (None, None, None);
        self.save_time(&game, self.now().saturating_sub(GRACE));
        self.follow_tv(Some(Happened::GameEnded));
        let next = self.session.take_next();
        if self.has_exited {
            return Ok(());
        }
        let was_open = self.ui.is_some();
        if !was_open {
            self.restart_ui();
        }
        if let Some(next) = next {
            // Before it opens, as the interface has to give it the front.
            self.come(Asked::ByItself);
            self.open(&next);
            self.send_games();
            self.find_games(false);
        } else if was_open {
            // Sent before, so that it comes back already on the main screen.
            self.send(&ToUi::Ended(game.id));
            self.come(Asked::ByItself);
            self.send_games();
            self.find_games(false);
        }
        Ok(())
    }

    /// Saves the time of the game that is still open, as the agent is about to end.
    pub(super) fn save_open_game(&mut self) {
        if let Some(game) = self.current.take() {
            self.save_time(&game, self.now());
        }
    }

    /// Adds the time since the game showed its window, if it did.
    fn save_time(&mut self, game: &Current, end: Duration) {
        let Some(since) = game.since else { return };
        let seconds = end.saturating_sub(since).as_secs();
        self.log(format!("{} ended after {seconds} s", log_name(&game.id)));
        let now = SystemTime::now().duration_since(UNIX_EPOCH);
        let now = now.map_or(0, |now| now.as_secs());
        if let Err(error) = self.played.add(&game.id, seconds, now) {
            self.log(format!("time not saved: {:?}", error.raw_os_error()));
        }
    }
}

/// Size of a window of a game, as far as it matters to know whether the game is ready.
fn kind(window: HWND) -> Window {
    let ((width, height), (screen_width, screen_height)) = size_on_screen(window);
    let area = |width: i32, height: i32| i64::from(width) * i64::from(height);
    if width < SMALLEST || height < SMALLEST {
        Window::None
    } else if area(width, height) * 4 >= area(screen_width, screen_height) {
        Window::Large
    } else {
        Window::Small
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(value: u64) -> Duration {
        Duration::from_millis(value)
    }

    #[test]
    fn resume_waits_for_the_release() {
        let release = Release {
            window: 1,
            since: ms(1000),
        };
        assert!(release.ready(ms(1000), true));
        assert!(!release.ready(ms(1499), false));
        assert!(release.ready(ms(1500), false));
    }

    #[test]
    fn a_gap_that_ended_by_itself_is_forgotten() {
        let mut splash = Splash::new(ms(1000));
        assert!(splash.hides_home(ms(5000), true, false));
        splash.forget_gap();
        assert_eq!(splash.gap, None);
        // Another one has all its time.
        assert!(splash.hides_home(ms(9000), true, false));
        assert!(splash.hides_home(ms(11_999), true, false));
    }

    #[test]
    fn the_art_stays_between_the_windows_of_a_game() {
        let mut splash = Splash::new(ms(1000));
        assert!(splash.hides_home(ms(5000), true, false));
        assert!(splash.hides_home(ms(7999), true, false));
        assert!(!splash.hides_home(ms(8000), true, false));
        // With a window, without processes, or long after it opened, there is nothing to wait for.
        assert!(!Splash::new(ms(1000)).hides_home(ms(5000), true, true));
        assert!(!Splash::new(ms(1000)).hides_home(ms(5000), false, false));
        assert!(!Splash::new(ms(1000)).hides_home(ms(31_000), true, false));
    }
}
