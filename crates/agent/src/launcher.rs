//! The launcher itself: keeps the interface open, reads the controller, opens games and brings the
//! interface back when they close, or when the user calls it.

use std::collections::VecDeque;
use std::error::Error;
use std::fmt::Display;
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Write};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::{self, sleep};
use std::time::{Duration, Instant};

use tv_core::call::{Front, Reaction, react};
use tv_core::displays::Mode;
use tv_core::game::{Button, Card, FromUi, Game, Launch, Status, ToUi, from_line, to_line};
use tv_core::gesture::Gesture;
use tv_core::pad_input::Sample;
use tv_core::pads::{Pads, SLOTS};
use tv_core::session::{Cover, Session};
use tv_core::steam;
use tv_core::tv_session::Happened;
use windows::Win32::Foundation::HWND;

use self::game::{Current, Release, Splash};
use self::tv::{Awake, Tv};
use crate::art::{Library, Prepared};
use crate::closing::Closing;
use crate::folder_games;
use crate::foreground::{
    Asked, Attempt, bring_to_front, foreground, is_full_screen, main_window, process_of, restore,
};
use crate::pad_source::{PadFile, PadSource};
use crate::played::Played;
use crate::processes::{may_be_inside, real_path};
use crate::signals::{self, Signal};
use crate::store::{Offline, Online, Store};
use crate::system;
use crate::tv::News;
use crate::xinput::XInput;

mod game;
mod tv;

const NO_WINDOW: u32 = 0x0800_0000;

/// How often the controller is read while the interface is in front, and otherwise. A tap may take
/// less than a tenth of a second.
const READ: Duration = Duration::from_millis(8);
const READ_BEHIND: Duration = Duration::from_millis(15);
/// How often empty slots are read, as asking for them is slow. Without a controller and without a
/// game, nothing else happens in between.
const FIND_PADS: Duration = Duration::from_secs(2);
/// The same with something to follow.
const LOOK: Duration = Duration::from_millis(250);
/// Times that the interface tries to come to the front when it should be there.
const TRIES: u32 = 5;

/// The file with what the user chose, in the folder of the data.
pub const SETTINGS: &str = "settings.json";

type Outcome<T> = Result<T, Box<dyn Error>>;

/// Where things are. Only the proofs change them.
pub struct Options {
    pub data: PathBuf,
    pub steam: Option<PathBuf>,
    /// Folders whose subfolders are games.
    pub games: Vec<PathBuf>,
    /// Shows only the game with this id.
    pub only: Option<String>,
    pub offline: bool,
    /// Reads the controller from this file, instead of the real ones.
    pub pad: Option<PathBuf>,
    pub log: PathBuf,
    /// Starts without the interface, which opens on a chosen display or when called.
    pub background: bool,
    /// Hides every display while this file has a `0`.
    pub display: Option<PathBuf>,
    /// Used instead of the best mode of a chosen display.
    pub mode: Option<Mode>,
}

/// Limits how often the interface is opened again after it closes by itself.
#[derive(Debug, Default)]
pub struct Restarts(VecDeque<Duration>);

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

/// What reaches the main loop from other threads.
enum Event {
    /// From the interface with this number.
    Ui(u32, FromUi),
    /// The interface with this number closed.
    UiClosed(u32),
    Art(String, Prepared),
    /// Windows opened the program of this game, or could not, with the code of the error.
    Opened(String, Option<i32>),
    /// The program was started once more.
    Signal(Signal),
    /// From the thread of the displays.
    Tv(News),
}

/// The process of the interface.
struct Ui {
    number: u32,
    process: Child,
    input: ChildStdin,
}

/// Runs the launcher until it gets the signal to quit. If it is already running, shows that one.
pub fn run(options: Options) -> Outcome<()> {
    let Some(_only_copy) = system::only_copy() else {
        return match signals::send(Signal::Open) {
            true => Ok(()),
            false => Err("the launcher is already running".into()),
        };
    };
    fs::create_dir_all(&options.data)?;
    let mut launcher = Launcher::new(options)?;
    let sender = launcher.sender.clone();
    signals::listen(move |signal| {
        let _ = sender.send(Event::Signal(signal));
    })?;
    let opened = match launcher.options.background {
        true => {
            launcher.has_exited = true;
            Ok(())
        }
        false => {
            launcher.follow_tv(Some(Happened::Called));
            launcher.open_ui()
        }
    };
    let outcome = opened.and_then(|()| launcher.play());
    launcher.close_ui();
    launcher.undo_tv();
    match &outcome {
        Ok(()) => launcher.log("exit"),
        Err(error) => launcher.log(format!("error: {error}")),
    }
    outcome
}

struct Launcher {
    options: Options,
    start: Instant,
    log: File,
    events: Receiver<Event>,
    sender: Sender<Event>,
    /// Games to prepare the art of, with their other names.
    art: Sender<Vec<(Game, Vec<String>)>>,
    /// Only reads what is on the disk.
    library: Library,
    played: Played,
    games: Vec<Game>,
    ui: Option<Ui>,
    uis: u32,
    restarts: Restarts,
    /// The user closed the interface, which only opens again when called.
    has_exited: bool,
    /// The interface shows the menu of the running game once it is open.
    pauses: bool,
    /// Times left to bring the interface to the front, and who wants it there.
    tries: u32,
    asked: Asked,
    /// Windows that were minimized for it.
    minimized: Vec<HWND>,
    was_in_front: bool,
    session: Session,
    current: Option<Current>,
    next_watch: Duration,
    /// The interface came to the front over a running game, and still shows its art.
    is_back: bool,
    splash: Option<Splash>,
    closing: Option<Closing>,
    release: Option<Release>,
    /// The user did not leave the opening screen.
    is_watched: bool,
    cover: Cover,
    is_covering: bool,
    pad_source: Option<Box<dyn PadSource>>,
    pads: Pads,
    connected: [bool; SLOTS],
    next_search: Duration,
    awake: Awake,
    tv: Tv,
}

impl Launcher {
    fn new(options: Options) -> Outcome<Self> {
        let (sender, events) = channel();
        let store: Box<dyn Store> = if options.offline {
            Box::new(Offline)
        } else {
            Box::new(Online::default())
        };
        let library = |store| Library::new(options.data.clone(), options.steam.clone(), store);
        let tv_sender = sender.clone();
        let art = prepare_art(library(store), sender.clone());
        let pad_source: Option<Box<dyn PadSource>> = match &options.pad {
            Some(file) => Some(Box::new(PadFile::new(file.clone()))),
            // Without it, the keyboard still works.
            None => XInput::load().ok().map(|real| Box::new(real) as _),
        };
        Ok(Self {
            start: Instant::now(),
            log: File::create(&options.log)?,
            events,
            sender,
            art,
            library: library(Box::new(Offline)),
            played: Played::load(&options.data.join("played.json")),
            games: Vec::new(),
            ui: None,
            uis: 0,
            restarts: Restarts::default(),
            has_exited: false,
            pauses: false,
            tries: 0,
            asked: Asked::default(),
            minimized: Vec::new(),
            was_in_front: false,
            session: Session::new(),
            current: None,
            next_watch: Duration::ZERO,
            is_back: false,
            splash: None,
            closing: None,
            release: None,
            is_watched: false,
            cover: Cover::default(),
            is_covering: false,
            pad_source,
            pads: Pads::default(),
            connected: [false; SLOTS],
            next_search: Duration::ZERO,
            awake: Awake::default(),
            tv: Tv::start(&options, tv_sender),
            options,
        })
    }

    fn now(&self) -> Duration {
        self.start.elapsed()
    }

    /// Writes a line with the time. Only ids and states, never paths or data of an account.
    fn log(&mut self, text: impl Display) {
        let _ = writeln!(self.log, "{:9.3} {text}", self.now().as_secs_f32());
    }

    fn play(&mut self) -> Outcome<()> {
        loop {
            let in_front = self.is_ui_in_front();
            let first = if in_front {
                // More exact than waiting for an event.
                sleep(READ);
                None
            } else {
                let wait = if self.has_pad() {
                    READ_BEHIND
                } else if self.tries > 0 || self.current.is_some() || self.tv.session.is_waiting() {
                    LOOK
                } else {
                    FIND_PADS
                };
                self.events.recv_timeout(wait).ok()
            };
            let events: Vec<Event> = first.into_iter().chain(self.events.try_iter()).collect();
            for event in events {
                if !self.take(event)? {
                    return Ok(());
                }
            }
            if in_front && !self.was_in_front {
                // The user may still hold a button of the game that closed.
                self.pads.ignore_held();
                self.ignore_mouse();
                if matches!(self.session.status(), Status::Running(_)) {
                    self.is_back = true;
                    self.next_watch = self.now();
                }
            }
            if in_front {
                // From now on, whoever leaves it wants to.
                self.tries = 0;
                self.asked = Asked::ByItself;
                self.minimized.clear();
            } else {
                self.is_back = false;
                self.splash.iter_mut().for_each(Splash::forget_gap);
            }
            self.was_in_front = in_front;
            self.follow_tv(None);
            self.follow_mouse(in_front);
            self.read_pads(in_front);
            self.give_front();
            self.update_cover();
            if self.current.is_some() && self.now() >= self.next_watch {
                self.watch()?;
            }
            if self.tries > 0 && !in_front {
                self.insist();
            }
        }
    }

    /// Acts on an event and returns whether to go on.
    fn take(&mut self, event: Event) -> Outcome<bool> {
        let current = self.ui.as_ref().map(|ui| ui.number);
        match event {
            Event::Ui(number, message) if Some(number) == current => match message {
                FromUi::Ready => {
                    self.log("ready");
                    self.come_soon(self.asked);
                    self.send(&ToUi::Controller(self.has_pad()));
                    self.refresh();
                    self.send_status();
                    if std::mem::take(&mut self.pauses) {
                        self.send(&ToUi::Paused);
                    }
                }
                FromUi::Play(id) => self.open(&id),
                FromUi::BigPicture => {
                    if let Err(error) = self.open_steam("steam://open/bigpicture") {
                        self.log(format!("no Big Picture: {:?}", error.raw_os_error()));
                        // Shows the message again.
                        self.send_status();
                    }
                }
                FromUi::Close => self.close(None),
                FromUi::Switch(next) => self.close(Some(next)),
                FromUi::KeepWaiting => {
                    self.session.keep_waiting(self.now());
                    self.send_status();
                }
                FromUi::ForceClose => self.force_close(),
                FromUi::Exit => {
                    self.log("the user closed the interface");
                    self.close_ui();
                    self.follow_tv(Some(Happened::Exit));
                }
            },
            Event::Tv(news) => self.hear_tv(news),
            Event::Signal(Signal::Open) => self.show(),
            Event::Signal(Signal::Quit) => {
                self.save_open_game();
                return Ok(false);
            }
            Event::UiClosed(number) if Some(number) == current => {
                if let Some(mut ui) = self.ui.take() {
                    let code = ui.process.wait().ok().and_then(|status| status.code());
                    self.log(format!("interface closed by itself: {code:?}"));
                }
                // Over a running game, it waits until the game ends.
                if self
                    .current
                    .as_ref()
                    .is_none_or(|game| game.since.is_none())
                {
                    self.restart_ui();
                }
            }
            Event::Ui(..) | Event::UiClosed(_) => {}
            Event::Opened(id, error) => {
                if self.current.as_ref().is_some_and(|game| game.id == id) {
                    match error {
                        None => self.session.opened(self.now()),
                        Some(_) => self.fail_to_open(error),
                    }
                }
            }
            Event::Art(id, prepared) => {
                let art = prepared.art;
                self.send(&ToUi::Art {
                    id: id.clone(),
                    art,
                });
                let game = self.games.iter_mut().find(|game| game.id == id);
                if let (Some(game), Some(name)) = (game, prepared.name)
                    && game.name != name
                {
                    game.name = name;
                    self.send_games();
                }
            }
        }
        Ok(true)
    }

    fn open_ui(&mut self) -> Outcome<()> {
        let program = std::env::current_exe()?.with_file_name("tv-ui.exe");
        let mut command = Command::new(program);
        if let Some(display) = self.tv.chosen() {
            let (x, y) = display.position;
            command.arg("--at").arg(format!("{x},{y}"));
        }
        let mut process = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .creation_flags(NO_WINDOW)
            .spawn()
            .map_err(|error| format!("the interface cannot be opened: {error}"))?;
        let (Some(input), Some(output)) = (process.stdin.take(), process.stdout.take()) else {
            return Err("the interface has no input or output".into());
        };
        self.uis += 1;
        let (number, sender) = (self.uis, self.sender.clone());
        thread::spawn(move || {
            for line in BufReader::new(output).lines().map_while(Result::ok) {
                if let Some(message) = from_line(&line) {
                    let _ = sender.send(Event::Ui(number, message));
                }
            }
            let _ = sender.send(Event::UiClosed(number));
        });
        self.ui = Some(Ui {
            number,
            process,
            input,
        });
        self.is_covering = false;
        self.log("interface opened");
        Ok(())
    }

    /// Opens the interface after it closed by itself. If that keeps happening, waits for the user
    /// to call it, as nothing else would answer the controller.
    fn restart_ui(&mut self) {
        let outcome = match self.restarts.allow(self.now()) {
            true => self.open_ui(),
            false => Err("the interface closed too many times".into()),
        };
        if let Err(error) = outcome {
            self.log(format!("error: {error}"));
            self.has_exited = true;
        }
    }

    fn send(&mut self, message: &ToUi) {
        if let Some(ui) = &mut self.ui {
            // If it closed, its thread tells.
            let _ = ui.input.write_all(to_line(message).as_bytes());
        }
    }

    fn send_status(&mut self) {
        self.send(&ToUi::Status(self.session.status()));
    }

    fn ui_window(&self) -> Option<HWND> {
        main_window(&[self.ui.as_ref()?.process.id()])
    }

    fn is_ui_in_front(&self) -> bool {
        let front = process_of(foreground());
        self.ui.as_ref().is_some_and(|ui| ui.process.id() == front)
    }

    /// Brings the interface to the front now, and keeps trying if it fails.
    fn come(&mut self, asked: Asked) {
        self.come_soon(asked);
        self.bring_ui();
    }

    /// The same, but starts to try in the next turn of the loop.
    fn come_soon(&mut self, asked: Asked) {
        (self.tries, self.asked) = (TRIES, asked);
        self.minimized.clear();
    }

    /// Tries once to bring the interface to the front. By itself, it does not disturb a game.
    fn bring_ui(&mut self) {
        if self.ui.is_none() {
            self.tries = 0;
            return;
        }
        let Some(window) = self.ui_window() else {
            return;
        };
        let games: Vec<PathBuf> = self
            .games
            .iter()
            .map(|game| real_path(&game.folder))
            .collect();
        let is_shy = self.asked == Asked::ByItself;
        let attempt = if is_shy && may_be_inside(process_of(foreground()), &games) {
            Attempt::default()
        } else {
            let pids = self.game_pids().unwrap_or_default();
            bring_to_front(window, &pids, &games, self.asked)
        };
        self.log(format!("interface to the front: {:?}", attempt.method));
        self.minimized.extend(attempt.minimized);
        if attempt.method.is_some() {
            self.tries = 0;
            return;
        }
        self.tries = self.tries.saturating_sub(1);
        if self.tries == 0 {
            // It did not help, so the user gets back what was there.
            for window in self.minimized.drain(..).rev() {
                restore(window);
            }
        }
    }

    /// Windows does not always allow it the first time, nor a new window to open in front.
    fn insist(&mut self) {
        let is_free = matches!(self.session.status(), Status::Idle | Status::TimedOut(_));
        if is_free || self.asked == Asked::ByUser {
            self.bring_ui();
        } else {
            self.tries = 0;
        }
    }
    /// Lists the games again, and asks for the art that is missing.
    fn refresh(&mut self) {
        let mut games = match &self.options.steam {
            Some(steam) => steam::installed(steam),
            None => Vec::new(),
        };
        let mut names = Vec::new();
        for found in folder_games::installed(&self.options.games) {
            names.push((found.game.id.clone(), found.names));
            games.push(found.game);
        }
        if let Some(only) = &self.options.only {
            games.retain(|game| game.id == *only);
        }
        for game in &mut games {
            if let Some(name) = self.library.ready(game).name {
                game.name = name;
            }
        }
        self.played.apply(&mut games);
        steam::sort(&mut games);
        self.log(format!("{} games", games.len()));
        self.games = games;
        self.send_games();
        let missing = self.games.iter().filter(|game| self.library.is_due(game));
        let missing = missing.map(|game| {
            let names = names.iter().find(|(id, _)| *id == game.id);
            let names = names.map(|(_, names)| names.clone()).unwrap_or_default();
            (game.clone(), names)
        });
        let _ = self.art.send(missing.collect());
    }

    fn send_games(&mut self) {
        let card = |game: &Game| Card {
            id: game.id.clone(),
            name: game.name.clone(),
            minutes: game.minutes,
            last_played: game.last_played,
            from_steam: matches!(game.launch, Launch::Steam(_)),
            art: self.library.ready(game).art,
        };
        let cards = self.games.iter().map(card).collect();
        self.send(&ToUi::Games(cards));
    }

    /// Reads the controllers. The presses only matter to the interface while it is on the screen.
    fn read_pads(&mut self, in_front: bool) {
        let Some(source) = &self.pad_source else {
            return;
        };
        let now = self.start.elapsed();
        let search = now >= self.next_search;
        if search {
            self.next_search = now + FIND_PADS;
        }
        let before = self.has_pad();
        let samples = std::array::from_fn(|slot| {
            (self.connected[slot] || search)
                .then(|| source.sample(slot as u32))
                .flatten()
        });
        self.connected = samples.map(|sample| sample.is_some());
        let in_use = samples.iter().flatten().any(Sample::in_use);
        if self.awake.update(now, in_use) {
            system::keep_awake();
        }
        let news = self.pads.update(now, samples);
        if before != news.connected {
            self.send(&ToUi::Controller(news.connected));
        }
        if in_front || self.is_covering {
            for press in news.presses {
                // It leaves the opening screen, which then no longer has to be above anything.
                self.is_watched &= press != Button::B;
                self.send(&ToUi::Press(press));
            }
        }
        if let Some(gesture) = news.gesture {
            self.answer(gesture);
        } else if !self.pads.all_released() {
            self.come_after_mouse();
        }
    }

    fn has_pad(&self) -> bool {
        self.connected.contains(&true)
    }

    /// The user calls the launcher with the controller.
    fn answer(&mut self, gesture: Gesture) {
        let window = foreground();
        let pids = self.game_pids().unwrap_or_default();
        let front = if self.is_ui_in_front() {
            Front::Launcher
        } else if pids.contains(&process_of(window)) {
            Front::Game
        } else if is_full_screen(window) {
            Front::FullScreen
        } else {
            Front::Other
        };
        let reaction = react(gesture, front, &self.session.status());
        self.log(format!("{gesture:?} with {front:?} in front: {reaction:?}"));
        match reaction {
            Reaction::Nothing => {}
            Reaction::Forward => self.send(&ToUi::Call),
            Reaction::Show => self.show(),
        }
    }

    /// Brings the interface to the front, over whatever is there. Opens it if it is closed.
    fn show(&mut self) {
        self.has_exited = false;
        self.follow_tv(Some(Happened::Called));
        self.splash.iter_mut().for_each(Splash::forget_gap);
        let status = self.session.status();
        let is_running = matches!(status, Status::Running(_));
        if is_running || matches!(status, Status::Stuck(..)) {
            self.session.forget_next();
        }
        if self.ui.is_none() {
            self.asked = Asked::ByUser;
            self.pauses = is_running;
            if let Err(error) = self.open_ui() {
                self.log(format!("error: {error}"));
            }
            return;
        }
        if is_running {
            self.send(&ToUi::Paused);
        }
        self.come(Asked::ByUser);
    }
}
/// Starts the thread that prepares images, one game at a time.
fn prepare_art(library: Library, sender: Sender<Event>) -> Sender<Vec<(Game, Vec<String>)>> {
    let (jobs, received) = channel::<Vec<(Game, Vec<String>)>>();
    thread::spawn(move || {
        for (game, names) in received.iter().flatten() {
            // The same game may have been asked for twice.
            if library.is_due(&game) {
                let prepared = library.prepare(&game, &names);
                let _ = sender.send(Event::Art(game.id, prepared));
            }
        }
    });
    jobs
}

/// The folder where the launcher keeps its data.
pub fn data_folder() -> Outcome<PathBuf> {
    let base = std::env::var_os("APPDATA").ok_or("APPDATA is not set")?;
    Ok(Path::new(&base).join("tv-launcher"))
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
