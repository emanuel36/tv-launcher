//! The launcher itself: keeps the interface open, reads the controller, opens games and brings the
//! interface back when they close, or when the user calls it.

use std::error::Error;
use std::fmt::Display;
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Write};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::{self, sleep};
use std::time::Duration;

use tv_core::battery::{Battery, Pad};
use tv_core::call::{Front, Reaction, react};
use tv_core::displays::Mode;
use tv_core::game::{Button, FromUi, Game, Power, Section, Status, ToUi, from_line, to_line};
use tv_core::gesture::Gesture;
use tv_core::pad_input::Sample;
use tv_core::pads::{Pads, SLOTS};
use tv_core::rows::Row;
use tv_core::session::{Cover, Session};
use tv_core::tv_session::Happened;
use windows::Win32::Foundation::HWND;

use self::game::{Current, Release, Splash};
use self::games::{Brought, Listed, Program, Work};
use self::restarts::Restarts;
use self::tv::{Awake, Tv};
use crate::art::Library;
use crate::closing::Closing;
use crate::foreground::{
    Asked, Attempt, bring_to_front, foreground, is_full_screen, is_of, process_of, restore,
    window_of_ui,
};
use crate::pad_source::{Controllers, PadFile, PadSource};
use crate::played::Played;
use crate::power::{self, Pending};
use crate::processes::may_be_inside;
use crate::signals::{self, Signal};
use crate::startup::{self, Startup};
use crate::store::{Offline, Online, Store};
use crate::system;
use crate::tray::{self, Choice, Look, Tray};
use crate::tv::News;

mod choices;
mod game;
mod games;
mod restarts;
mod tv;

const NO_WINDOW: u32 = 0x0800_0000;

/// How often the controller is read while the interface is in front, and otherwise. A tap may take
/// less than a tenth of a second.
const READ: Duration = Duration::from_millis(8);
const READ_BEHIND: Duration = Duration::from_millis(15);
/// How often empty slots are read, as asking for them is slow. Without a controller and without a
/// game, nothing else happens in between.
const FIND_PADS: Duration = Duration::from_secs(2);
/// How often the batteries are read, which change slowly.
const READ_BATTERIES: Duration = Duration::from_secs(30);
/// How often the interface hears of the controllers, if anything about them changed.
const TELL_PADS: Duration = Duration::from_secs(1);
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
    /// The folder with shortcuts of programs, instead of what is installed.
    pub programs: Option<PathBuf>,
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
    /// The name of the entry that starts it with Windows.
    pub name: String,
    /// Gets what would be done to the PC, which is left alone.
    pub power: Option<PathBuf>,
}

/// What reaches the main loop from other threads.
enum Event {
    /// From the interface with this number.
    Ui(u32, FromUi),
    /// The interface with this number closed.
    UiClosed(u32),
    /// The images of this game are ready.
    Art(Game),
    /// From the threads that look for games.
    Brought(Brought),
    /// Windows opened the program of this game, or could not, with the code of the error.
    Opened(String, Option<i32>),
    /// The program was started once more.
    Signal(Signal),
    /// The user chose something from the tray.
    Tray(Choice),
    /// From the thread of the displays.
    Tv(News),
    /// Windows did not do this, with the code of the error.
    Refused(Power, i32),
}

/// The process of the interface.
struct Ui {
    number: u32,
    process: Child,
    input: ChildStdin,
    /// It has asked for what to show.
    is_ready: bool,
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
    system::end_after_others();
    let mut launcher = Launcher::new(options)?;
    let sender = launcher.sender.clone();
    signals::listen(move |signal| {
        let _ = sender.send(Event::Signal(signal));
    })?;
    // Until everything is undone, as the launcher is there until then.
    let _tray = launcher.show_in_tray();
    let opened = match launcher.options.background {
        true => {
            launcher.has_exited = true;
            Ok(())
        }
        false => {
            launcher.follow_tv(Some(Happened::Called));
            // Ready before the interface asks for them.
            launcher.find_games(false);
            // From the Start menu.
            launcher.come_by_mouse();
            launcher.open_ui()
        }
    };
    let outcome = opened.and_then(|()| launcher.play());
    launcher.close_ui();
    launcher.follow_settings();
    launcher.undo_tv();
    match &outcome {
        Ok(()) => launcher.log("exit"),
        Err(error) => launcher.log(format!("error: {error}")),
    }
    outcome
}

/// What the log calls a game. The names of the other programs of the user stay out of it.
fn log_name(id: &str) -> String {
    match id.strip_prefix("app-").and_then(|it| it.rsplit('-').next()) {
        Some(hash) => format!("app-{hash}"),
        None => id.to_owned(),
    }
}

struct Launcher {
    options: Options,
    /// By the clock that stops while the PC sleeps, as nobody plays then.
    start: Duration,
    log: File,
    events: Receiver<Event>,
    sender: Sender<Event>,
    /// Games to prepare the art of.
    art: Sender<Vec<Listed>>,
    finder: Sender<Work>,
    programs: Sender<Program>,
    /// Only reads what is on the disk.
    library: Library,
    played: Played,
    /// Everything that can be shown, once it was found.
    all: Vec<Listed>,
    has_games: bool,
    ui: Option<Ui>,
    uis: u32,
    restarts: Restarts,
    /// The user closed the interface, which only opens again when called.
    has_exited: bool,
    /// The interface shows the menu of the running game once it is open.
    pauses: bool,
    /// The screen that the user asked for, until the interface is there to show it.
    section: Option<Section>,
    /// Times left to bring the interface to the front, and who wants it there.
    tries: u32,
    asked: Asked,
    /// It comes to the front because of this program, and not of a click.
    is_called: bool,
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
    batteries: [Battery; SLOTS],
    /// The same as it was read, to believe it only the second time.
    last_read: [Battery; SLOTS],
    next_batteries: Duration,
    /// What the interface knows of the controllers, and whether it shows all of it.
    told_pads: Vec<Pad>,
    shows_pads: bool,
    next_tell: Duration,
    awake: Awake,
    startup: Startup,
    power: Option<Pending>,
    /// Windows is ending, so nothing opens by itself.
    is_ending: bool,
    /// The interface was to open meanwhile, and does so if Windows goes on.
    opens_later: bool,
    tv: Tv,
}

impl Launcher {
    fn new(options: Options) -> Outcome<Self> {
        let (sender, events) = channel();
        let store = || -> Box<dyn Store> {
            match options.offline {
                true => Box::new(Offline),
                false => Box::new(Online::default()),
            }
        };
        let library = |store| Library::new(options.data.clone(), options.steam.clone(), store);
        let tv_sender = sender.clone();
        let art = games::start_art(library(store()), sender.clone());
        let libraries = [library(store()), library(store())];
        let programs = games::start_programs(libraries, sender.clone());
        let finder = games::start_finder(&options, sender.clone());
        let pad_source: Option<Box<dyn PadSource>> = Some(match &options.pad {
            Some(file) => Box::new(PadFile::new(file.clone())),
            None => Box::new(Controllers::start()),
        });
        Ok(Self {
            start: system::awake_time(),
            log: File::create(&options.log)?,
            events,
            sender,
            art,
            finder,
            programs,
            library: library(Box::new(Offline)),
            played: Played::load(&options.data.join("played.json")),
            all: Vec::new(),
            has_games: false,
            ui: None,
            uis: 0,
            restarts: Restarts::default(),
            has_exited: false,
            pauses: false,
            section: None,
            tries: 0,
            asked: Asked::default(),
            is_called: false,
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
            batteries: [Battery::Unknown; SLOTS],
            last_read: [Battery::Unknown; SLOTS],
            next_batteries: Duration::ZERO,
            told_pads: Vec::new(),
            shows_pads: false,
            next_tell: Duration::ZERO,
            awake: Awake::default(),
            startup: Startup::new(
                &options.name,
                &std::env::current_exe()?.with_file_name(startup::PROGRAM),
            ),
            power: None,
            is_ending: false,
            opens_later: false,
            tv: Tv::start(&options, tv_sender),
            options,
        })
    }

    fn now(&self) -> Duration {
        system::awake_time().saturating_sub(self.start)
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
                } else if self.tries > 0
                    || self.current.is_some()
                    || self.power.is_some()
                    || self.opens_later
                    || self.tv.is_trying()
                    || self.tv.session.is_waiting()
                {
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
                self.arrive();
                // Only here, as it is still in front for a moment after it is minimized.
                self.tv.is_away = false;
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
            self.follow_trial();
            self.follow_mouse(in_front);
            self.read_pads(in_front);
            self.follow_power();
            self.follow_settings();
            self.open_later();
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
                    self.ui.iter_mut().for_each(|ui| ui.is_ready = true);
                    self.come_soon(self.asked);
                    self.send_settings();
                    self.shows_pads = false;
                    self.send(&ToUi::Pads(self.told_pads.clone()));
                    if self.has_games {
                        self.send_games();
                    }
                    self.find_games(false);
                    self.send_status();
                    if std::mem::take(&mut self.pauses) {
                        self.send(&ToUi::Paused);
                    }
                    if let Some(section) = self.section.take() {
                        self.send(&ToUi::GoTo(section));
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
                FromUi::Power(power) => {
                    self.log(format!("the user asked for {power:?}"));
                    self.power = Some(Pending::new(power, self.now()));
                }
                FromUi::Set(row, value) => self.set(row, value),
                FromUi::Auto(id, is_on) => self.set_auto(&id, is_on),
                FromUi::Picture(id, picture) => self.choose_picture(id, picture),
                FromUi::KeepPicture(is_good) => self.keep_picture(is_good),
                FromUi::Show(id, is_shown) => self.show_game(&id, is_shown),
                FromUi::SetUp => self.change(|settings| settings.is_set_up = true),
                FromUi::Search => self.find_games(true),
                FromUi::Browse(path) => self.browse(path),
                FromUi::Look(path) => self.look_into(path, false),
                FromUi::Add(path) => self.look_into(path, true),
                FromUi::Watch(is_on) => {
                    self.shows_pads = is_on;
                    self.next_tell = Duration::ZERO;
                }
            },
            Event::Refused(power, code) => self.log(format!("no {power:?}: {code:#x}")),
            Event::Tv(News::Ending(done)) => {
                self.log("Windows is ending");
                self.save_open_game();
                self.close_ui();
                self.undo_tv();
                // Windows only waits for this.
                let _ = done.send(());
                return Ok(false);
            }
            Event::Tv(news) => self.hear_tv(news),
            Event::Signal(Signal::Open) | Event::Tray(Choice::Open) => self.show_by_mouse(),
            Event::Tray(Choice::Settings) => self.show_section(Section::Settings),
            Event::Tray(Choice::ChooseGames) => self.show_section(Section::ChooseGames),
            Event::Tray(Choice::Startup) => {
                self.set(Row::Startup, usize::from(self.startup.is_on()));
                // The settings may be on the screen.
                self.send_settings();
            }
            Event::Signal(Signal::Quit) | Event::Tray(Choice::Quit) => {
                self.save_open_game();
                return Ok(false);
            }
            Event::UiClosed(number) if Some(number) == current => {
                let ui = self.ui.take();
                let code = ui.and_then(|mut ui| ui.process.wait().ok()?.code());
                self.log(format!("interface closed by itself: {code:?}"));
                self.end_trial();
                // Without an error, the user closed its window, which is the same as Exit. While a
                // game is open, it is needed again later. Windows may also be ending.
                if code == Some(0) && self.current.is_none() && self.may_open() {
                    self.close_ui();
                    self.follow_tv(Some(Happened::Exit));
                    return Ok(true);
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
            Event::Art(game) => {
                let prepared = self.library.ready(&game);
                let (id, art) = (game.id.clone(), prepared.art);
                self.send(&ToUi::Art { id, art });
                let listed = self.all.iter().find(|it| it.game.id == game.id);
                let is_new = |name| listed.is_some_and(|it| it.game.name != name);
                if prepared.name.is_some_and(is_new) {
                    self.send_games();
                }
            }
            Event::Brought(brought) => self.take_brought(brought),
        }
        Ok(true)
    }

    /// Without the icon, the launcher works as before.
    fn show_in_tray(&mut self) -> Option<Tray> {
        let (file, startup) = (self.tv.file(), self.startup.clone());
        let look = move || Look {
            language: file.read().language.unwrap_or_else(system::language),
            starts_with_windows: startup.is_on(),
        };
        let sender = self.sender.clone();
        let tell = move |choice| _ = sender.send(Event::Tray(choice));
        let tray = tray::start(look, tell);
        if let Err(error) = &tray {
            self.log(format!("no icon in the tray: {:?}", error.code()));
        }
        tray.ok()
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
            is_ready: false,
        });
        self.is_covering = false;
        self.is_called = true;
        self.log("interface opened");
        Ok(())
    }

    /// Whether the interface may open by itself, which it does not while Windows ends. Windows may
    /// end the interface or the game before it tells this program.
    fn may_open(&mut self) -> bool {
        let may = !self.is_ending && !system::is_ending();
        self.opens_later |= !may;
        may
    }

    /// Opens what had to wait, if Windows did not end after all.
    fn open_later(&mut self) {
        if !self.opens_later || !self.may_open() {
            return;
        }
        self.opens_later = false;
        if self.ui.is_none() && !self.has_exited && self.current.is_none() {
            self.restart_ui();
        }
    }

    /// Opens the interface after it closed by itself. If that keeps happening, waits for the user
    /// to call it, as nothing else would answer the controller.
    fn restart_ui(&mut self) {
        if !self.may_open() {
            return;
        }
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
        window_of_ui(self.ui.as_ref()?.process.id())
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
        self.is_called = !self.is_ui_in_front();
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
        let games = self.game_folders();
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
            self.is_called = false;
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

    /// Does to the PC what the user asked for, once the buttons are released.
    fn follow_power(&mut self) {
        let (now, all_released) = (self.now(), self.pads.all_released());
        let is_due = |pending: &mut Pending| pending.is_due(now, all_released);
        let Some(Pending { power, .. }) = self.power.take_if(is_due) else {
            return;
        };
        self.log(format!("{power:?} now"));
        let (sender, fake) = (self.sender.clone(), self.options.power.clone());
        thread::spawn(move || {
            if let Err(error) = power::act(power, fake.as_deref()) {
                let _ = sender.send(Event::Refused(power, error.code().0));
            }
        });
    }

    /// Reads the controllers. The presses only matter to the interface while it is on the screen.
    fn read_pads(&mut self, in_front: bool) {
        let Some(source) = &self.pad_source else {
            return;
        };
        let now = self.now();
        let search = now >= self.next_search;
        if search {
            self.next_search = now + FIND_PADS;
        }
        let samples = std::array::from_fn(|slot| {
            (self.connected[slot] || search)
                .then(|| source.sample(slot as u32))
                .flatten()
        });
        let connected = samples.map(|sample| sample.is_some());
        let has_changed = connected != self.connected;
        self.connected = connected;
        if has_changed || now >= self.next_batteries {
            self.next_batteries = now + READ_BATTERIES;
            // Only those that are there, as the others are slow.
            let read = std::array::from_fn(|slot| match connected[slot] {
                true => source.battery(slot as u32),
                false => Battery::Unknown,
            });
            self.batteries = std::array::from_fn(|slot| read[slot].after(self.last_read[slot]));
            self.last_read = read;
        }
        if has_changed {
            self.log(format!("controllers in the slots: {connected:?}"));
        }
        let in_use = samples.iter().flatten().any(Sample::in_use);
        if in_use {
            self.use_controller();
        }
        if self.awake.update(now, in_use) {
            system::keep_awake();
        }
        let news = self.pads.update(now, samples);
        if has_changed || now >= self.next_tell {
            self.next_tell = now + TELL_PADS;
            self.tell_pads(now);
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

    /// Tells the interface what changed. The numbers of the card matter only while it is open.
    fn tell_pads(&mut self, now: Duration) {
        let mut pads = self.pads.describe(now, self.batteries);
        if !self.shows_pads {
            for pad in &mut pads {
                (pad.drift, pad.minutes) = (None, 0);
            }
        }
        if pads != self.told_pads {
            self.told_pads.clone_from(&pads);
            self.send(&ToUi::Pads(pads));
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
        } else if is_of(window, &pids) {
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
        // Until it is ready, it hears of what the user wants with everything else.
        if !self.ui.as_ref().is_some_and(|ui| ui.is_ready) {
            self.asked = Asked::ByUser;
            self.pauses = is_running;
            if self.ui.is_none()
                && let Err(error) = self.open_ui()
            {
                self.log(format!("error: {error}"));
            }
            return;
        }
        if is_running {
            self.send(&ToUi::Paused);
        }
        if let Some(section) = self.section.take() {
            self.send(&ToUi::GoTo(section));
        }
        self.come(Asked::ByUser);
    }

    /// The same, on one of its screens.
    fn show_section(&mut self, section: Section) {
        self.section = Some(section);
        self.show_by_mouse();
    }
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
    fn the_log_has_no_names_of_programs() {
        assert_eq!(log_name("app-my-program-00ff"), "app-00ff");
        assert_eq!(log_name("steam-620"), "steam-620");
        assert_eq!(log_name("pc-d-some-game"), "pc-d-some-game");
    }
}
