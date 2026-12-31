//! The thread that watches the displays, and prepares a TV for the launcher and undoes it. All of
//! it may take seconds.

use std::cell::RefCell;
use std::fs;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::thread;
use std::time::{Duration, Instant};

use tv_core::displays::{Display, Mode, Picture};
use tv_core::settings::Settings;
use tv_core::trial::Shown;
use tv_core::tv_session::{Before, HdrUndo};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DBT_DEVTYP_DEVICEINTERFACE, DEV_BROADCAST_DEVICEINTERFACE_W,
    DEVICE_NOTIFY_WINDOW_HANDLE, DefWindowProcW, DispatchMessageW, GetMessageW, MSG,
    PBT_APMRESUMEAUTOMATIC, RegisterClassW, RegisterDeviceNotificationW, WINDOW_EX_STYLE,
    WM_DEVICECHANGE, WM_DISPLAYCHANGE, WM_ENDSESSION, WM_POWERBROADCAST, WM_QUERYENDSESSION,
    WNDCLASSW, WS_POPUP,
};
use windows::core::{GUID, Result, w};

use crate::displays::{self, Screen};
use crate::files;
use crate::settings_file::SettingsFile;
use crate::sound::Sound;

/// Windows tells of a change several times in a row.
const SETTLE: Duration = Duration::from_secs(1);
/// After signing in, a display may be ready later without any notice.
pub const EARLY: Duration = Duration::from_secs(60);
const LOOK_EARLY: Duration = Duration::from_secs(2);
/// The sound of a display may be ready after its picture.
const FIND_SOUND: Duration = Duration::from_secs(20);
const TRY_SOUND: Duration = Duration::from_secs(1);
/// What could not be undone is tried again for this long, such as the sound of a headset that
/// connects late.
const UNDO_AGAIN: Duration = Duration::from_secs(60);
const TRY_UNDO: Duration = Duration::from_secs(1);
/// How long to try to leave a picture that the user did not want, before Windows takes its own.
const GO_BACK: Duration = Duration::from_secs(10);
/// Windows waits about 5 s for each program when it ends.
const END: Duration = Duration::from_secs(4);
/// How often to see which output has the sound.
const LOOK_SOUND: Duration = Duration::from_secs(30);
/// How often the thread wakes up while something is about to happen, and otherwise.
const BUSY: Duration = Duration::from_millis(250);
const CALM: Duration = Duration::from_secs(5);
/// `GUID_DEVINTERFACE_MONITOR`
const MONITORS: GUID = GUID::from_u128(0xe6f07b5f_ee97_4a90_b076_33f57bf4eaa7);

pub struct Options {
    pub settings: SettingsFile,
    /// The file with what has to be undone.
    pub before: PathBuf,
    /// Only for the proofs: hides every display while this file has a `0`.
    pub fake: Option<PathBuf>,
    /// Only for the proofs: used instead of the best mode of a display.
    pub mode: Option<Mode>,
}

/// From the main loop.
pub enum Order {
    Apply {
        id: String,
        only_sound: bool,
    },
    /// Shows this picture on the display of the session, whatever is saved, and answers with
    /// `Shown`. Starts a session if there is none.
    Show {
        id: String,
        picture: Picture,
    },
    /// The same, for the picture that was there before. It is tried until it works.
    GoBack {
        id: String,
        picture: Picture,
    },
    /// Undoes everything, and then answers.
    Undo(Sender<()>),
}

/// For the main loop.
pub enum News {
    /// The displays in use, after a change.
    Displays(Vec<Display>),
    /// The picture is ready. The sound may come later.
    Ready,
    /// The picture that was asked for, and what came out of it.
    Shown(Picture, Shown),
    /// A line for the log.
    Note(String),
    /// Windows wants to end, and may still not do it.
    Asked,
    /// It did not end.
    Kept,
    /// It ends now, and waits a few seconds for an answer.
    Ending(Sender<()>),
    /// The PC slept and woke up.
    Woke,
}

enum Work {
    Order(Order),
    /// Windows says that something about the displays changed.
    Changed,
    Woke,
    /// Something that only matters to the main loop.
    Pass(News),
}

/// The displays in use now, as the launcher should see them.
pub fn visible(fake: Option<&PathBuf>) -> Result<Vec<Screen>> {
    let is_hidden = |file| fs::read_to_string(file).is_ok_and(|text| text.trim() == "0");
    match fake {
        Some(file) if is_hidden(file) => Ok(Vec::new()),
        _ => displays::active(),
    }
}

/// Starts the thread, which ends when the returned sender is dropped.
pub fn start(options: Options, tell: impl Fn(News) + Send + 'static) -> Sender<Order> {
    let (orders, received) = channel();
    let (sender, work) = channel();
    let changes = sender.clone();
    thread::spawn(move || {
        if let Err(error) = listen(changes) {
            // The first minute and every call of the launcher still find the displays.
            eprintln!("no notice of displays: {error}");
        }
    });
    thread::spawn(move || {
        for order in received {
            if sender.send(Work::Order(order)).is_err() {
                return;
            }
        }
    });
    thread::spawn(move || Worker::new(options, tell).run(&work));
    orders
}

/// While displays may appear without notice: after signing in and after waking up.
#[derive(Debug)]
struct Early(Duration);

impl Early {
    fn from(now: Duration) -> Self {
        Self(now + EARLY)
    }

    fn is_on(&self, now: Duration) -> bool {
        now < self.0
    }
}

/// Waits until a series of events ends.
#[derive(Debug, Default)]
struct Settle(Option<Duration>);

impl Settle {
    fn event(&mut self, now: Duration) {
        self.0 = Some(now);
    }

    /// Whether the last event was long enough ago. Only once for each series.
    fn due(&mut self, now: Duration) -> bool {
        self.0
            .take_if(|last| now.saturating_sub(*last) >= SETTLE)
            .is_some()
    }
}

struct Worker<T> {
    options: Options,
    tell: T,
    start: Instant,
    settings: Settings,
    before: Before,
    /// Without it, the sound stays where it is.
    sound: Option<Sound>,
    screens: Vec<Screen>,
    settle: Settle,
    early: Early,
    /// What the fake file had.
    was_fake: Option<String>,
    next_look: Duration,
    next_sound: Duration,
    session: Option<Session>,
    /// Until when to go on undoing the last one, and when to try again.
    undoing: Option<(Duration, Duration)>,
    /// The same, for going back to the picture before.
    going_back: Option<(Duration, Duration)>,
}

/// What was done to the display of the session.
struct Session {
    id: String,
    /// The launcher opens by itself on it. On the others, only a picture that the user chose for
    /// them changes.
    is_auto: bool,
    /// The one that was asked for last. Without it, the one of the settings counts.
    picture: Option<Picture>,
    has_mode: bool,
    has_hdr: bool,
    /// Until when to look for its sound output, and when to try again.
    finding: Option<(Duration, Duration)>,
    /// Its output, once it has the sound.
    output: Option<String>,
}

impl<T: Fn(News)> Worker<T> {
    fn new(options: Options, tell: T) -> Self {
        Self {
            start: Instant::now(),
            settings: options.settings.read(),
            before: files::load(&options.before),
            sound: Sound::new().ok(),
            screens: Vec::new(),
            settle: Settle::default(),
            early: Early::from(Duration::ZERO),
            was_fake: None,
            next_look: Duration::ZERO,
            next_sound: Duration::ZERO,
            session: None,
            undoing: None,
            going_back: None,
            options,
            tell,
        }
    }

    fn run(&mut self, work: &Receiver<Work>) {
        loop {
            self.turn();
            let is_finding = self.session.as_ref().is_some_and(|it| it.finding.is_some());
            let is_busy = is_finding
                || self.undoing.is_some()
                || self.going_back.is_some()
                || self.settle.0.is_some()
                || self.options.fake.is_some()
                || self.early.is_on(self.now());
            match work.recv_timeout(if is_busy { BUSY } else { CALM }) {
                Ok(Work::Changed) => self.settle.event(self.now()),
                Ok(Work::Woke) => self.wake_up(),
                Ok(Work::Pass(news)) => (self.tell)(news),
                Ok(Work::Order(Order::Apply { id, only_sound })) => self.apply(id, only_sound),
                Ok(Work::Order(Order::Show { id, picture })) => _ = self.show(&id, picture),
                Ok(Work::Order(Order::GoBack { id, picture })) => {
                    if self.show(&id, picture) == Shown::Refused {
                        let now = self.now();
                        self.going_back = Some((now + GO_BACK, now + TRY_UNDO));
                    }
                }
                Ok(Work::Order(Order::Undo(done))) => {
                    self.undo();
                    let _ = done.send(());
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    }

    fn now(&self) -> Duration {
        self.start.elapsed()
    }

    fn note(&self, text: impl Into<String>) {
        (self.tell)(News::Note(text.into()));
    }

    fn turn(&mut self) {
        if let Some(fake) = &self.options.fake {
            let content = fs::read_to_string(fake).ok();
            if content != self.was_fake {
                self.was_fake = content;
                self.settle.event(self.now());
            }
        }
        let now = self.now();
        if self.settle.due(now) {
            self.look(true);
        } else if self.early.is_on(now) && now >= self.next_look {
            self.next_look = now + LOOK_EARLY;
            self.look(false);
        }
        if let Some((_, next)) = self.session.as_ref().and_then(|session| session.finding)
            && now >= next
        {
            self.find_sound();
        }
        if let Some((until, next)) = self.undoing
            && now >= next
        {
            self.undo_again(now >= until);
        }
        if let Some((until, next)) = self.going_back
            && now >= next
        {
            self.go_back_again(until);
        }
        if now >= self.next_sound && self.settle.0.is_none() {
            self.next_sound = now + LOOK_SOUND;
            self.look_at_sound();
        }
    }

    /// Looks for the displays again, and for the sound of the one of the session.
    fn wake_up(&mut self) {
        let now = self.now();
        self.early = Early::from(now);
        self.next_look = now;
        self.settle.event(now);
        let with_sound = self.session.as_mut().filter(|it| it.output.is_some());
        if let Some(session) = with_sound {
            session.output = None;
            session.finding = Some((now + EARLY, now + TRY_SOUND));
        }
        (self.tell)(News::Woke);
    }

    /// Sees which displays there are. `is_change` tells of them even if they are the same, as
    /// their size may be another.
    fn look(&mut self, is_change: bool) {
        self.settings = self.options.settings.read();
        let screens = match visible(self.options.fake.as_ref()) {
            Ok(screens) => screens,
            Err(error) => return self.note(format!("displays unknown: {:?}", error.code())),
        };
        let is_other = self.screens != screens;
        self.screens = screens;
        if is_other || is_change {
            let displays = self.screens.iter().map(|it| it.display.clone());
            (self.tell)(News::Displays(displays.collect()));
        }
        if self.session.is_none() {
            self.undo_left();
        }
    }

    fn is_auto(&self, screen: &Screen) -> bool {
        self.settings.is_auto(&screen.display.id)
    }

    fn save(&self) {
        if let Err(error) = files::save(&self.options.before, &self.before) {
            self.note(format!("nothing saved to undo: {:?}", error.raw_os_error()));
        }
    }

    fn apply(&mut self, id: String, only_sound: bool) {
        let screen = self.begin(&id);
        if let Some(screen) = screen.filter(|_| !only_sound) {
            self.apply_picture(&screen);
        }
        (self.tell)(News::Ready);
    }

    fn show(&mut self, id: &str, picture: Picture) -> Shown {
        let screen = self.begin(id);
        if let Some(session) = &mut self.session {
            session.picture = Some(picture);
            session.has_hdr = false;
        }
        let shown = screen.map_or(Shown::Refused, |screen| self.apply_picture(&screen));
        // Windows does not tell of every change.
        self.settle.event(self.now());
        (self.tell)(News::Shown(picture, shown));
        shown
    }

    /// The picture before was refused, maybe because the display was not ready.
    fn go_back_again(&mut self, until: Duration) {
        self.going_back = None;
        let Some(session) = &mut self.session else {
            return;
        };
        session.has_hdr = false;
        let id = session.id.clone();
        let screen = self.screens.iter().find(|it| it.display.id == id).cloned();
        let shown = screen.map_or(Shown::Refused, |screen| self.apply_picture(&screen));
        let now = self.now();
        self.settle.event(now);
        if shown != Shown::Refused {
            self.note("the picture before is back");
        } else if now < until {
            self.going_back = Some((until, now + TRY_UNDO));
        } else {
            self.note("the picture before does not come back");
            self.undo_mode();
            self.undo_hdr(|it| it == id);
        }
    }

    /// Starts a session on a display, unless it is the one that there is, and returns the display
    /// if it is connected.
    fn begin(&mut self, id: &str) -> Option<Screen> {
        self.settings = self.options.settings.read();
        self.going_back = None;
        if self.session.as_ref().is_some_and(|it| it.id != id) {
            self.undo();
        }
        let now = self.now();
        let screen = self.screens.iter().find(|it| it.display.id == id).cloned();
        // The program that streams it takes care of its picture and sound.
        let is_virtual = screen.as_ref().is_some_and(|it| it.display.is_virtual);
        let is_auto = self.settings.is_auto(id);
        let finds_sound = self.settings.sound && is_auto && !is_virtual;
        let finding = finds_sound.then_some((now + FIND_SOUND, now));
        match &mut self.session {
            // The user turned it on during the session.
            Some(session) if is_auto && !session.is_auto => {
                (session.is_auto, session.has_hdr, session.finding) = (true, false, finding);
            }
            Some(_) => {}
            None => {
                self.session = Some(Session {
                    id: id.to_owned(),
                    is_auto,
                    picture: None,
                    has_mode: false,
                    has_hdr: false,
                    finding,
                    output: None,
                });
            }
        }
        screen
    }

    /// Gives a display the picture that the user wants there.
    fn apply_picture(&mut self, screen: &Screen) -> Shown {
        let Some(session) = self.session.as_ref().filter(|_| !screen.display.is_virtual) else {
            return Shown::Same;
        };
        let saved = self.settings.picture(&session.id);
        let picture = session.picture.unwrap_or(saved);
        let is_auto = session.is_auto;
        let outcomes = [
            self.apply_mode(screen, &picture, is_auto),
            self.apply_hdr(screen, &picture, is_auto),
        ];
        match outcomes {
            _ if outcomes.contains(&Shown::Refused) => Shown::Refused,
            _ if outcomes.contains(&Shown::Other) => Shown::Other,
            _ => Shown::Same,
        }
    }

    fn apply_mode(&mut self, screen: &Screen, picture: &Picture, is_auto: bool) -> Shown {
        let can = &screen.display.can;
        if can.modes.is_empty() {
            return Shown::Same;
        }
        let is_best = is_auto && picture.size.is_none() && picture.hz.is_none();
        let fake = self.options.mode.filter(|_| is_best);
        let mode = fake.unwrap_or_else(|| can.mode_for(picture, is_auto));
        let start = Instant::now();
        match screen.set_mode(mode) {
            Ok(false) => Shown::Same,
            Ok(true) => {
                self.session.iter_mut().for_each(|it| it.has_mode = true);
                let Mode { width, height, hz } = mode;
                let took = start.elapsed().as_millis();
                self.note(format!("mode {width}x{height}@{hz} in {took} ms"));
                Shown::Other
            }
            Err(error) => {
                self.note(format!("mode: {}", error.message()));
                Shown::Refused
            }
        }
    }

    /// Once for each session and each choice, so that the user can change it in Windows.
    fn apply_hdr(&mut self, screen: &Screen, picture: &Picture, is_auto: bool) -> Shown {
        let is_done = |session: &mut Session| std::mem::replace(&mut session.has_hdr, true);
        if self.session.as_mut().is_none_or(is_done) {
            return Shown::Same;
        }
        let Some(now) = screen.hdr() else {
            return Shown::Same;
        };
        let id = &screen.display.id;
        let before = self.before.hdr.get(id).copied().unwrap_or(now);
        let wanted = picture.hdr.unwrap_or(is_auto || before);
        if wanted == now {
            return Shown::Same;
        }
        self.before.start_hdr(id, now);
        self.save();
        let start = Instant::now();
        let outcome = screen.set_hdr(wanted);
        let took = start.elapsed().as_millis();
        match outcome {
            Ok(()) => {
                self.note(format!("HDR is {wanted} in {took} ms"));
                Shown::Other
            }
            Err(error) => {
                self.note(format!("HDR: {}", error.message()));
                Shown::Refused
            }
        }
    }

    /// Moves the sound to the display of the session, once its output is there.
    fn find_sound(&mut self) {
        let now = self.now();
        let Some(session) = &mut self.session else {
            return;
        };
        let screen = self.screens.iter().find(|it| it.display.id == session.id);
        let container = screen.and_then(Screen::container);
        let sound = self.sound.as_ref();
        let output = sound.and_then(|sound| sound.output_of(container?));
        let (Some(sound), Some(output)) = (sound, output) else {
            let until = session.finding.map_or(now, |(until, _)| until);
            session.finding = (now < until).then_some((until, now + TRY_SOUND));
            if session.finding.is_none() {
                self.note("this display has no sound");
            }
            return;
        };
        session.finding = None;
        session.output = Some(output.clone());
        let current = sound.default_output();
        if let Some(current) = &current {
            self.before.saw_sound(current, *current == output);
        }
        self.before.start_sound(&output);
        self.save();
        if current.as_ref() != Some(&output) {
            let moved = self.sound.as_ref().map(|sound| sound.set_default(&output));
            self.note(match moved {
                Some(Err(error)) => format!("sound: {}", error.message()),
                _ => "the sound is on the display".into(),
            });
        }
    }

    /// Whether the user moved the sound away from the TV during the session.
    fn is_sound_moved(&self) -> bool {
        let output = self.session.as_ref().and_then(|it| it.output.as_ref());
        let (Some(sound), Some(output)) = (&self.sound, output) else {
            return false;
        };
        sound.is_available(output) && sound.default_output().as_ref() != Some(output)
    }

    /// Takes note of the output in use at the desk, or of a change by hand during a session.
    fn look_at_sound(&mut self) {
        if self.is_sound_moved() {
            self.note("the user moved the sound");
            (self.before.sound, self.next_sound) = (None, self.now() + LOOK_SOUND);
            self.session.iter_mut().for_each(|it| it.output = None);
            return self.save();
        }
        let is_on_tv = self.session.as_ref().is_some_and(|it| it.is_auto);
        let Some(sound) = self.sound.as_ref().filter(|_| !is_on_tv) else {
            return;
        };
        let Some(current) = sound.default_output() else {
            return;
        };
        let mut chosen = self.screens.iter().filter(|screen| self.is_auto(screen));
        let is_of_tv = chosen.any(|screen| {
            let container = screen.container();
            container.and_then(|it| sound.output_of(it)).as_ref() == Some(&current)
        });
        let old = self.before.desk_sound.clone();
        self.before.saw_sound(&current, is_of_tv);
        if self.before.desk_sound != old {
            self.save();
        }
    }

    fn undo(&mut self) {
        let is_moved = self.is_sound_moved();
        self.undo_mode();
        (self.session, self.undoing, self.going_back) = (None, None, None);
        let is_left = self.undo_hdr(|_| true) | self.undo_sound(is_moved, false);
        self.go_on_undoing(is_left);
    }

    fn undo_mode(&mut self) {
        let had_mode = |it: &mut Session| std::mem::take(&mut it.has_mode);
        if self.session.as_mut().is_some_and(had_mode) {
            let outcome = displays::restore_modes();
            self.note(match outcome {
                Ok(()) => "mode undone".into(),
                Err(error) => format!("mode: {}", error.message()),
            });
        }
    }

    fn go_on_undoing(&mut self, is_left: bool) {
        let now = self.now();
        let until = self.undoing.map_or(now + UNDO_AGAIN, |(until, _)| until);
        self.undoing = is_left.then_some((until, now + TRY_UNDO));
    }

    /// Tries what is left of the last session, unless another one began that needs it.
    fn undo_again(&mut self, is_last: bool) {
        let session = self.session.as_ref();
        let is_over = session.is_none_or(|it| !it.is_auto);
        let id = session.map(|it| it.id.clone());
        let is_left = is_over
            && self.undo_hdr(|it| Some(it) != id.as_deref()) | self.undo_sound(false, is_last)
            && !is_last;
        self.go_on_undoing(is_left);
    }

    /// Undoes what another run of the program left, or what had to wait for a display.
    fn undo_left(&mut self) {
        if self.undoing.is_some() {
            return;
        }
        let is_waiting = |id: &String| !self.settings.is_auto(id);
        let waiting: Vec<String> = self
            .before
            .hdr
            .keys()
            .filter(|id| is_waiting(id))
            .cloned()
            .collect();
        self.undo_hdr(|id| waiting.iter().any(|it| it == id));
        if !self.screens.iter().any(|screen| self.is_auto(screen)) {
            let is_left = self.undo_sound(false, false);
            self.go_on_undoing(is_left);
        }
    }

    /// Undoes the HDR of the connected displays that pass the filter. The others wait. Returns
    /// whether one that is connected has to be tried again.
    fn undo_hdr(&mut self, filter: impl Fn(&str) -> bool) -> bool {
        let mut is_left = false;
        for screen in self.screens.clone() {
            let id = &screen.display.id;
            if !filter(id) {
                continue;
            }
            let outcome = match self.before.hdr_to_undo(id, screen.hdr()) {
                None => continue,
                Some(HdrUndo::Done) => Ok(()),
                Some(HdrUndo::Set(is_on)) => screen.set_hdr(is_on).map_err(|it| it.message()),
                Some(HdrUndo::Later) => Err("its state is not known".into()),
            };
            if let Err(error) = outcome {
                // It stays in the file, for the next time.
                self.note_first(format!("HDR: {error}"));
                is_left = true;
                continue;
            }
            self.before.hdr.remove(id);
            self.save();
            self.note("HDR undone");
        }
        is_left
    }

    /// Gives the sound back, and returns whether to try again.
    fn undo_sound(&mut self, changed_by_hand: bool, is_last: bool) -> bool {
        if self.before.sound.is_none() {
            return false;
        }
        let outcome = match (&self.sound, self.before.sound_to_restore(changed_by_hand)) {
            (_, None) => Ok("the sound stays where it is"),
            (Some(sound), Some(output)) if sound.is_available(output) => {
                let moved = sound.set_default(output);
                moved.map(|()| "sound undone").map_err(|it| it.message())
            }
            _ => Err("its output is not there".into()),
        };
        let is_left = self.before.end_sound(outcome.is_ok(), is_last);
        match outcome {
            Ok(text) => self.note(text),
            Err(_) if is_last => self.note("the sound stays where it is"),
            Err(error) => self.note_first(format!("sound: {error}")),
        }
        if !is_left {
            self.save();
        }
        is_left
    }

    /// Not again for each new try.
    fn note_first(&self, text: String) {
        if self.undoing.is_none() {
            self.note(text);
        }
    }
}

thread_local! {
    /// Where the window of this thread sends its notices.
    static CHANGES: RefCell<Option<Sender<Work>>> = const { RefCell::new(None) };
}

/// Tells the thread of the displays, if it is still there.
fn pass(work: Work) {
    CHANGES.with_borrow(|changes| {
        if let Some(changes) = changes {
            let _ = changes.send(work);
        }
    });
}

/// Opens a hidden window that hears about displays, and reads its messages until the program ends.
fn listen(changes: Sender<Work>) -> Result<()> {
    CHANGES.set(Some(changes));
    unsafe {
        let instance = GetModuleHandleW(None)?;
        let class = WNDCLASSW {
            lpfnWndProc: Some(hear),
            hInstance: instance.into(),
            lpszClassName: w!("TvLauncherDisplays"),
            ..Default::default()
        };
        RegisterClassW(&class);
        // Windows that only get messages do not hear about displays, so this is a real one.
        let window = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            class.lpszClassName,
            w!(""),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instance.into()),
            None,
        )?;
        let filter = DEV_BROADCAST_DEVICEINTERFACE_W {
            dbcc_size: size_of::<DEV_BROADCAST_DEVICEINTERFACE_W>() as u32,
            dbcc_devicetype: DBT_DEVTYP_DEVICEINTERFACE.0,
            dbcc_classguid: MONITORS,
            ..Default::default()
        };
        // Without it, the other message still tells of most changes.
        let _ = RegisterDeviceNotificationW(
            window.into(),
            (&raw const filter).cast(),
            DEVICE_NOTIFY_WINDOW_HANDLE,
        );
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).0 > 0 {
            DispatchMessageW(&message);
        }
    }
    Ok(())
}

extern "system" fn hear(window: HWND, message: u32, first: WPARAM, second: LPARAM) -> LRESULT {
    match message {
        WM_DISPLAYCHANGE | WM_DEVICECHANGE => pass(Work::Changed),
        WM_POWERBROADCAST if first.0 as u32 == PBT_APMRESUMEAUTOMATIC => pass(Work::Woke),
        WM_QUERYENDSESSION => pass(Work::Pass(News::Asked)),
        WM_ENDSESSION if first.0 == 0 => pass(Work::Pass(News::Kept)),
        WM_ENDSESSION => {
            let (done, heard) = channel();
            pass(Work::Pass(News::Ending(done)));
            // Windows ends the program when this returns.
            let _ = heard.recv_timeout(END);
        }
        _ => {}
    }
    unsafe { DefWindowProcW(window, message, first, second) }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn looks_often_after_waking_up() {
        let seconds = Duration::from_secs;
        let early = Early::from(Duration::ZERO);
        assert!(early.is_on(seconds(59)));
        assert!(!early.is_on(seconds(60)));
        let early = Early::from(seconds(500));
        assert!(early.is_on(seconds(559)));
        assert!(!early.is_on(seconds(560)));
    }

    #[test]
    fn asks_again_after_the_last_event() {
        let ms = Duration::from_millis;
        let mut settle = Settle::default();
        assert!(!settle.due(ms(5000)));
        settle.event(ms(0));
        settle.event(ms(800));
        assert!(!settle.due(ms(1799)));
        assert!(settle.due(ms(1800)));
        assert!(!settle.due(ms(1801)));
    }
}
