//! The launcher itself: keeps the interface open, reads the controller, opens games and brings the
//! interface back when they close.

use std::collections::VecDeque;
use std::error::Error;
use std::fmt::Display;
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, ErrorKind, Write};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::{self, sleep};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use tv_core::game::{Card, FromUi, Game, Launch, Status, ToUi, from_line, to_line};
use tv_core::pad_input::PadInput;
use tv_core::session::{Change, GRACE, Play, Session, Window};
use tv_core::steam;
use windows::Win32::Foundation::HWND;

use crate::art::{Library, Prepared};
use crate::folder_games;
use crate::foreground::{bring_to_front, foreground, main_window, process_of, size_on_screen};
use crate::played::Played;
use crate::processes::{may_be_inside, pids_in_folder, real_path};
use crate::store::{Offline, Online, Store};
use crate::system;
use crate::xinput::XInput;

const NO_WINDOW: u32 = 0x0800_0000;

/// How often the controller is read while the interface is in front, and otherwise.
const READ: Duration = Duration::from_millis(8);
const READ_BEHIND: Duration = Duration::from_millis(250);
/// How often empty slots are read, as asking for them is slow.
const FIND_PADS: Duration = Duration::from_secs(2);
const SLOTS: usize = 4;

/// How often the processes of the game are listed while it opens, and afterwards.
const WATCH_OPENING: Duration = Duration::from_millis(500);
const WATCH_RUNNING: Duration = Duration::from_secs(1);
/// How long a game has to take the front before it is said to be running.
const HAND_OVER: Duration = Duration::from_secs(1);
/// Smaller windows of a game are not shown to the user.
const SMALLEST: i32 = 200;
/// Times that the interface tries to come to the front when it should be there.
const TRIES: u32 = 5;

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
    pub log: PathBuf,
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
}

/// The process of the interface.
struct Ui {
    number: u32,
    process: Child,
    input: ChildStdin,
}

/// The game that was asked for.
struct Current {
    id: String,
    folder: PathBuf,
    /// When it showed its window.
    since: Option<Duration>,
}

/// Runs the launcher until the user exits. Does nothing if it is already running.
pub fn run(options: Options) -> Outcome<()> {
    let Some(_only_copy) = system::only_copy() else {
        return Err("the launcher is already running".into());
    };
    fs::create_dir_all(&options.data)?;
    let mut launcher = Launcher::new(options)?;
    let outcome = launcher.open_ui().and_then(|()| launcher.play());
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
    /// Times left to bring the interface to the front.
    tries: u32,
    was_in_front: bool,
    session: Session,
    current: Option<Current>,
    next_watch: Duration,
    xinput: Option<XInput>,
    pads: [PadInput; SLOTS],
    connected: [bool; SLOTS],
    next_search: Duration,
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
        let art = prepare_art(library(store), sender.clone());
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
            tries: 0,
            was_in_front: false,
            session: Session::new(),
            current: None,
            next_watch: Duration::ZERO,
            // Without it, the keyboard still works.
            xinput: XInput::load().ok(),
            pads: Default::default(),
            connected: [false; SLOTS],
            next_search: Duration::ZERO,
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
                self.events.recv_timeout(READ_BEHIND).ok()
            };
            let events: Vec<Event> = first.into_iter().chain(self.events.try_iter()).collect();
            for event in events {
                if !self.take(event)? {
                    return Ok(());
                }
            }
            if in_front && !self.was_in_front {
                // The user may still hold a button of the game that closed.
                self.pads.iter_mut().for_each(PadInput::ignore_held);
                // Shows the main screen at once, and not only when it is sure that the game ended.
                if matches!(self.session.status(), Status::Running(_)) {
                    self.send(&ToUi::Status(self.session.status()));
                }
            }
            if in_front {
                // From now on, whoever leaves it wants to.
                self.tries = 0;
            }
            self.was_in_front = in_front;
            self.read_pads(in_front);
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
                    self.tries = TRIES;
                    self.send(&ToUi::Controller(self.connected.contains(&true)));
                    self.refresh();
                    self.send(&ToUi::Status(self.session.status()));
                }
                FromUi::Play(id) => self.open(&id),
                FromUi::BigPicture => {
                    if let Err(error) = self.open_steam("steam://open/bigpicture") {
                        self.log(format!("no Big Picture: {:?}", error.raw_os_error()));
                        // Shows the message again.
                        self.send(&ToUi::Status(self.session.status()));
                    }
                }
                // Not possible yet, so the interface goes back to the real state.
                FromUi::Close | FromUi::Switch(_) | FromUi::KeepWaiting | FromUi::ForceClose => {
                    self.send(&ToUi::Status(self.session.status()));
                }
                FromUi::Exit => {
                    if let Some(game) = self.current.take() {
                        self.save_time(&game, self.now());
                    }
                    // Nothing could open the interface again yet, so the agent ends too.
                    return Ok(false);
                }
            },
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
                    self.restart_ui()?;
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
        let mut process = Command::new(program)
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
        self.log("interface opened");
        Ok(())
    }

    fn restart_ui(&mut self) -> Outcome<()> {
        if !self.restarts.allow(self.now()) {
            return Err("the interface closed too many times".into());
        }
        self.open_ui()
    }

    fn send(&mut self, message: &ToUi) {
        if let Some(ui) = &mut self.ui {
            // If it closed, its thread tells.
            let _ = ui.input.write_all(to_line(message).as_bytes());
        }
    }

    fn ui_window(&self) -> Option<HWND> {
        main_window(&[self.ui.as_ref()?.process.id()])
    }

    fn is_ui_in_front(&self) -> bool {
        let front = process_of(foreground());
        self.ui.as_ref().is_some_and(|ui| ui.process.id() == front)
    }

    /// Brings the interface to the front, unless a game is there. If it fails, `insist` goes on.
    fn bring_ui(&mut self) {
        let Some(window) = self.ui_window() else {
            return;
        };
        let games: Vec<PathBuf> = self
            .games
            .iter()
            .map(|game| real_path(&game.folder))
            .collect();
        let method = if may_be_inside(process_of(foreground()), &games) {
            None
        } else {
            bring_to_front(window, &self.game_pids().unwrap_or_default(), &games)
        };
        self.log(format!("interface to the front: {method:?}"));
        self.tries = match method {
            Some(_) => 0,
            None => self.tries.saturating_sub(1),
        };
    }

    /// Windows does not always allow it the first time, nor a new window to open in front.
    fn insist(&mut self) {
        match self.session.status() {
            Status::Idle | Status::TimedOut(_) => self.bring_ui(),
            _ => self.tries = 0,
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

    fn open(&mut self, id: &str) {
        let Some(game) = self.games.iter().find(|game| game.id == id).cloned() else {
            // The interface already shows it opening.
            self.send(&ToUi::Status(self.session.status()));
            return;
        };
        match self.session.play(self.now(), id) {
            Play::Open => {
                self.log(format!("open {id}"));
                self.current = Some(Current {
                    id: id.to_owned(),
                    folder: real_path(&game.folder),
                    since: None,
                });
                self.next_watch = self.now();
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
                let pids = self.game_pids().unwrap_or_default();
                if let Some(window) = main_window(&pids) {
                    self.send(&ToUi::Front(window.0 as isize));
                }
            }
            Play::Busy => {}
        }
        self.send(&ToUi::Status(self.session.status()));
    }

    /// The game of the moment could not be opened, so the interface says so at once.
    fn fail_to_open(&mut self, code: Option<i32>) {
        self.log(format!("it cannot be opened: {code:?}"));
        self.session.give_up();
        self.send(&ToUi::Status(self.session.status()));
        self.tries = TRIES;
    }

    /// Opens an address of Steam, which starts first if it is closed.
    fn open_steam(&self, address: &str) -> io::Result<()> {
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
    fn game_pids(&self) -> Option<Vec<u32>> {
        pids_in_folder(&self.current.as_ref()?.folder).ok()
    }

    /// Looks at the game that opens or runs.
    fn watch(&mut self) -> Outcome<()> {
        let is_running = self
            .current
            .as_ref()
            .is_some_and(|game| game.since.is_some());
        self.next_watch = self.now()
            + if is_running {
                WATCH_RUNNING
            } else {
                WATCH_OPENING
            };
        let Some(pids) = self.game_pids() else {
            return Ok(());
        };
        let window = main_window(&pids);
        let seen = window.map_or(Window::None, kind);
        match self.session.update(self.now(), !pids.is_empty(), seen) {
            None => {}
            Some(Change::Appeared) => {
                let now = self.now();
                if let Some(current) = &mut self.current {
                    current.since = Some(now);
                }
                self.log(format!("the game appeared with a window: {seen:?}"));
                if let Some(window) = window {
                    self.hand_over(window, &pids);
                }
                self.send(&ToUi::Status(self.session.status()));
            }
            Some(Change::TimedOut) => {
                self.log("the game did not appear");
                self.send(&ToUi::Status(self.session.status()));
                // What Steam asks may be in front, where the controller cannot answer it.
                self.tries = TRIES;
                self.bring_ui();
            }
            Some(Change::Ended) => self.finish()?,
        }
        Ok(())
    }

    /// Lets the game take the front from the interface, which is the one allowed to give it.
    fn hand_over(&mut self, window: HWND, pids: &[u32]) {
        let has_front = || pids.contains(&process_of(foreground()));
        let by_itself = has_front();
        if !by_itself {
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

    /// The game closed, so the interface comes back.
    fn finish(&mut self) -> Outcome<()> {
        let Some(game) = self.current.take() else {
            return Ok(());
        };
        self.save_time(&game, self.now().saturating_sub(GRACE));
        if self.ui.is_some() {
            // Sent before, so that it comes back already on the main screen.
            self.send(&ToUi::Ended(game.id));
            self.tries = TRIES;
            self.bring_ui();
            self.refresh();
        } else {
            self.restart_ui()?;
        }
        Ok(())
    }

    /// Adds the time since the game showed its window, if it did.
    fn save_time(&mut self, game: &Current, end: Duration) {
        let Some(since) = game.since else { return };
        let seconds = end.saturating_sub(since).as_secs();
        self.log(format!("{} ended after {seconds} s", game.id));
        let now = SystemTime::now().duration_since(UNIX_EPOCH);
        let now = now.map_or(0, |now| now.as_secs());
        if let Err(error) = self.played.add(&game.id, seconds, now) {
            self.log(format!("time not saved: {:?}", error.raw_os_error()));
        }
    }

    fn read_pads(&mut self, in_front: bool) {
        let Some(xinput) = &self.xinput else { return };
        let now = self.start.elapsed();
        let search = now >= self.next_search;
        if search {
            self.next_search = now + FIND_PADS;
        }
        let before = self.connected.contains(&true);
        let mut presses = Vec::new();
        for slot in 0..SLOTS {
            if !self.connected[slot] && !search {
                continue;
            }
            let sample = xinput.sample(slot as u32);
            self.connected[slot] = sample.is_some();
            let press = self.pads[slot].update(now, sample);
            presses.extend(press.filter(|_| in_front));
        }
        let after = self.connected.contains(&true);
        if before != after {
            self.send(&ToUi::Controller(after));
        }
        for press in presses {
            self.send(&ToUi::Press(press));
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
