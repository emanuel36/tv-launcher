//! What the launcher can show. Threads find it, so that the main loop never waits for a disk.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;

use tv_core::game::{Card, Entry, Found, Game, Launch, ToUi};
use tv_core::settings::{Settings, Sort};
use tv_core::steam;

use super::{Event, Launcher, Options};
use crate::art::Library;
use crate::folder_games::{self, FolderGame};
use crate::processes::{is_inside, real_path};
use crate::{browse, icons, programs};

/// Something that was found on this PC.
#[derive(Clone, Debug)]
pub(super) struct Listed {
    pub game: Game,
    /// The names it may have in a store, from the best to the worst.
    names: Vec<String>,
    /// It is a game for sure, so its name may be searched in a store. The names of the other
    /// programs of the user are private.
    is_game: bool,
    /// It was not there when the launcher started, and whether a search already told it.
    is_new: bool,
    is_told: bool,
}

impl Listed {
    fn new(found: FolderGame, is_game: bool) -> Self {
        Self {
            game: found.game,
            names: found.names,
            is_game,
            is_new: false,
            is_told: false,
        }
    }

    fn is_from_steam(&self) -> bool {
        matches!(self.game.launch, Launch::Steam(_))
    }
}

/// Where to look. Only the proofs change it.
#[derive(Clone)]
struct Places {
    steam: Option<PathBuf>,
    games: Vec<PathBuf>,
    /// The folder with shortcuts, instead of those of Windows.
    menu: Option<PathBuf>,
}

pub(super) enum Work {
    /// Looks for everything. The programs added by hand come from the settings.
    Find {
        added: Vec<PathBuf>,
        is_search: bool,
    },
    Browse(Option<PathBuf>),
}

/// A program that the user is looking at, or adds.
pub(super) struct Program {
    pub path: PathBuf,
    pub is_added: bool,
    /// What is known already, as it may belong to a game.
    pub all: Vec<Listed>,
}

/// What the threads bring.
pub(super) enum Brought {
    All {
        all: Vec<Listed>,
        is_search: bool,
    },
    Folder(Option<PathBuf>, Vec<Entry>),
    /// What a program is. It comes again when its images are there.
    Program {
        path: PathBuf,
        listed: Box<Listed>,
        is_added: bool,
    },
    /// Some icons are ready.
    Icons,
}

fn find(places: &Places, added: &[PathBuf]) -> Vec<Listed> {
    let steam = places.steam.as_deref().map_or(Vec::new(), steam::installed);
    let steam = steam.into_iter().map(|game| {
        let names = Vec::new();
        Listed::new(FolderGame { game, names }, true)
    });
    let folders = folder_games::installed(&places.games).into_iter();
    let mut all: Vec<Listed> = steam
        .chain(folders.map(|found| Listed::new(found, true)))
        .collect();
    let others = programs::found(places.menu.as_deref()).into_iter();
    let others: Vec<Listed> = others
        .filter(|found| match &found.game.launch {
            Launch::Program(program) => owner(&all, program).is_none(),
            Launch::Steam(_) => true,
        })
        .map(|found| Listed::new(found, false))
        .collect();
    all.extend(others);
    for program in added.iter().filter(|program| program.is_file()) {
        if let Some(listed) = recognize(program, &all) {
            put(&mut all, listed);
        }
    }
    all
}

/// The place of the game that a program belongs to.
fn owner(all: &[Listed], program: &Path) -> Option<usize> {
    all.iter()
        .position(|listed| is_inside(&listed.game.folder, program))
}

/// A program chosen by hand. In the folder of a game it is that game, which it opens from now on.
fn recognize(program: &Path, all: &[Listed]) -> Option<Listed> {
    let Some(index) = owner(all, program) else {
        return programs::game(program, None).map(|found| Listed::new(found, true));
    };
    let mut listed = all[index].clone();
    listed.is_game = true;
    if let Launch::Program(launch) = &mut listed.game.launch {
        *launch = program.to_owned();
    }
    Some(listed)
}

/// Adds it, or replaces the one with the same id.
fn put(all: &mut Vec<Listed>, listed: Listed) {
    match all.iter_mut().find(|it| it.game.id == listed.game.id) {
        Some(old) => *old = listed,
        None => all.push(listed),
    }
}

/// Takes the marks of what was already known, and returns how many are new to a search. `known` is
/// `None` the first time, when nothing is new.
fn mark(all: &mut [Listed], known: Option<&[Listed]>, is_search: bool) -> usize {
    let Some(known) = known else { return 0 };
    let mut count = 0;
    for listed in all {
        let before = known.iter().find(|it| it.game.id == listed.game.id);
        (listed.is_new, listed.is_told) =
            before.map_or((true, false), |it| (it.is_new, it.is_told));
        if is_search {
            listed.is_new &= !listed.is_told;
            listed.is_told = listed.is_new;
            count += usize::from(listed.is_new);
        }
    }
    count
}

/// The ones on the main screen, in the order of the settings. The game of the moment is always one
/// of them, whatever the user chose.
fn shown<'a>(all: &'a [Listed], settings: &Settings, current: Option<&str>) -> Vec<&'a Listed> {
    let is_current = |listed: &Listed| Some(listed.game.id.as_str()) == current;
    let mut shown: Vec<&Listed> = all
        .iter()
        .filter(|it| is_current(it) || settings.shows(&it.game.id, it.is_from_steam()))
        .collect();
    shown.sort_by_cached_key(|it| {
        let is_first = settings.sort == Sort::LastPlayed && is_current(it);
        (!is_first, steam::order(&it.game, settings.sort))
    });
    shown
}

impl Launcher {
    pub(super) fn game(&self, id: &str) -> Option<Game> {
        let listed = self.all.iter().find(|it| it.game.id == id);
        listed.map(|it| it.game.clone())
    }

    /// Where the games are. The other programs of the user are not games, such as a browser.
    pub(super) fn game_folders(&self) -> Vec<PathBuf> {
        let is_game =
            |it: &&Listed| it.is_game || self.tv.settings.shows(&it.game.id, it.is_from_steam());
        let games = self.all.iter().filter(is_game);
        games.map(|it| real_path(&it.game.folder)).collect()
    }

    /// Looks for games again. The result comes later.
    pub(super) fn find_games(&mut self, is_search: bool) {
        let added = self.tv.settings.added.clone();
        let _ = self.finder.send(Work::Find { added, is_search });
    }

    /// What a thread found, looked into or read.
    pub(super) fn take_brought(&mut self, brought: Brought) {
        match brought {
            Brought::All { mut all, is_search } => {
                if let Some(only) = &self.options.only {
                    all.retain(|it| it.game.id == *only);
                }
                let known = self.has_games.then_some(&self.all[..]);
                let count = mark(&mut all, known, is_search);
                (self.all, self.has_games) = (all, true);
                let shown = self.send_games();
                self.log(format!("{shown} games of {}", self.all.len()));
                if is_search {
                    self.send(&ToUi::Searched(count));
                }
                self.ask_for_art();
            }
            Brought::Folder(path, entries) => self.send(&ToUi::Folder { path, entries }),
            Brought::Program {
                path,
                listed,
                is_added: false,
            } => {
                let card = self.card(&listed);
                self.send(&ToUi::Recognized { path, card });
            }
            Brought::Program { path, listed, .. } => {
                let id = listed.game.id.clone();
                self.log(format!("added {id}"));
                let is_program = !listed.is_from_steam();
                self.change(move |settings| {
                    settings.chosen.insert(id.clone(), true);
                    settings.is_set_up = true;
                    if is_program && !settings.added.contains(&path) {
                        settings.added.push(path.clone());
                    }
                });
                put(&mut self.all, (*listed).clone());
                self.send_games();
                let card = self.card(&listed);
                self.send(&ToUi::Added(card));
                // One that is on its way may not know of it.
                self.find_games(false);
            }
            Brought::Icons => {
                self.send_games();
            }
        }
    }

    /// Sends what can be shown and what is, and returns how many are.
    pub(super) fn send_games(&mut self) -> usize {
        for listed in &mut self.all {
            if let Some(name) = self.library.ready(&listed.game).name {
                listed.game.name = name;
            }
            self.played.apply(&mut listed.game);
        }
        let settings = &self.tv.settings;
        let is_off = |it: &&Listed| it.is_from_steam() && !settings.steam;
        let mut found: Vec<&Listed> = self.all.iter().filter(|it| !is_off(it)).collect();
        found.sort_by_cached_key(|it| steam::order(&it.game, Sort::LastPlayed));
        let found = found.into_iter().map(|it| Found {
            card: self.card(it),
            is_shown: settings.shows(&it.game.id, it.is_from_steam()),
            is_new: it.is_new,
        });
        let found = found.collect();
        let current = self.current.as_ref().map(|game| game.id.as_str());
        let shown: Vec<Card> = match self.options.only {
            Some(_) => self.all.iter().map(|it| self.card(it)).collect(),
            None => shown(&self.all, settings, current)
                .into_iter()
                .map(|it| self.card(it))
                .collect(),
        };
        let count = shown.len();
        self.send(&ToUi::Games(shown));
        self.send(&ToUi::Found(found));
        count
    }

    fn card(&self, listed: &Listed) -> Card {
        let game = &listed.game;
        let ready = self.library.ready(game);
        let icon = self.library.icon(game);
        Card {
            id: game.id.clone(),
            name: ready.name.unwrap_or_else(|| game.name.clone()),
            minutes: game.minutes,
            last_played: game.last_played,
            from_steam: listed.is_from_steam(),
            icon: icon.is_file().then_some(icon),
            art: ready.art,
        }
    }

    /// Prepares the images and the icons that are missing.
    pub(super) fn ask_for_art(&mut self) {
        let settings = &self.tv.settings;
        let mut wanted = self.all.clone();
        for listed in &mut wanted {
            listed.is_game |= settings.shows(&listed.game.id, listed.is_from_steam());
        }
        let _ = self.art.send(wanted);
    }
}

/// Starts the thread that finds games and lists folders.
pub(super) fn start_finder(options: &Options, sender: Sender<Event>) -> Sender<Work> {
    let places = Places {
        steam: options.steam.clone(),
        games: options.games.clone(),
        menu: options.programs.clone(),
    };
    let (works, received) = channel();
    thread::spawn(move || {
        for work in received {
            let sender = sender.clone();
            let brought = match work {
                Work::Find { added, is_search } => Brought::All {
                    all: find(&places, &added),
                    is_search,
                },
                Work::Browse(path) => {
                    // A drive that is asleep does not hold back the others.
                    thread::spawn(move || {
                        let entries = browse::list(path.as_deref());
                        let _ = sender.send(Event::Brought(Brought::Folder(path, entries)));
                    });
                    continue;
                }
            };
            let _ = sender.send(Event::Brought(brought));
        }
    });
    works
}

/// Starts the thread that prepares images, one game at a time.
pub(super) fn start_art(library: Library, sender: Sender<Event>) -> Sender<Vec<Listed>> {
    let (jobs, received) = channel::<Vec<Listed>>();
    thread::spawn(move || {
        for wanted in received {
            // Those that have nothing else to wait for come first.
            let (games, others): (Vec<_>, Vec<_>) = wanted.into_iter().partition(|it| it.is_game);
            make_icons(&library, &others, &sender);
            for listed in &games {
                // The same game may have been asked for twice.
                if library.is_due(&listed.game) {
                    library.prepare(&listed.game, &listed.names);
                    let _ = sender.send(Event::Art(listed.game.clone()));
                }
            }
            make_icons(&library, &games, &sender);
        }
    });
    jobs
}

/// Makes the icons of the programs without a cover, once each.
fn make_icons(library: &Library, wanted: &[Listed], sender: &Sender<Event>) {
    let made = wanted.iter().filter(|it| make_icon(library, it)).count();
    if made > 0 {
        let _ = sender.send(Event::Brought(Brought::Icons));
    }
}

fn make_icon(library: &Library, listed: &Listed) -> bool {
    let Launch::Program(program) = &listed.game.launch else {
        return false;
    };
    let file = library.icon(&listed.game);
    !file.is_file()
        && library.ready(&listed.game).art.cover.is_none()
        && icons::save(program, &file).is_ok()
}

/// Starts the thread that finds out what a program is. It has its own library, as the other one may
/// be busy for long.
pub(super) fn start_programs(library: Library, sender: Sender<Event>) -> Sender<Program> {
    let (programs, received) = channel();
    thread::spawn(move || {
        while let Ok(program) = received.recv() {
            look_into(&library, latest(program, &received), &sender);
        }
    });
    programs
}

/// Skips the programs that the user already left behind, but never one to add.
fn latest(first: Program, received: &Receiver<Program>) -> Program {
    let mut program = first;
    while !program.is_added
        && let Ok(next) = received.try_recv()
    {
        program = next;
    }
    program
}

fn look_into(library: &Library, program: Program, sender: &Sender<Event>) {
    let Some(listed) = recognize(&program.path, &program.all) else {
        return;
    };
    make_icon(library, &listed);
    let tell = |is_added| {
        let _ = sender.send(Event::Brought(Brought::Program {
            path: program.path.clone(),
            listed: Box::new(listed.clone()),
            is_added,
        }));
    };
    tell(program.is_added);
    if !program.is_added && library.is_due(&listed.game) {
        library.prepare(&listed.game, &listed.names);
        tell(false);
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    fn listed(id: &str, launch: Launch) -> Listed {
        let game = Game {
            id: id.into(),
            name: id.to_uppercase(),
            folder: format!(r"D:\Games\{id}").into(),
            launch,
            minutes: None,
            last_played: None,
        };
        let names = Vec::new();
        Listed::new(FolderGame { game, names }, true)
    }

    fn steam(id: &str) -> Listed {
        listed(id, Launch::Steam(1))
    }

    fn program(id: &str) -> Listed {
        listed(
            id,
            Launch::Program(format!(r"D:\Games\{id}\game.exe").into()),
        )
    }

    fn ids(all: &[&Listed]) -> Vec<String> {
        all.iter().map(|it| it.game.id.clone()).collect()
    }

    #[test]
    fn the_running_game_stays_when_hidden() {
        let all = [steam("a"), steam("b"), program("c")];
        let mut settings = Settings::default();
        settings.chosen.insert("b".into(), false);
        assert_eq!(ids(&shown(&all, &settings, None)), ["a"]);
        assert_eq!(ids(&shown(&all, &settings, Some("b"))), ["b", "a"]);
        settings.steam = false;
        assert_eq!(ids(&shown(&all, &settings, Some("c"))), ["c"]);
        assert!(shown(&all, &settings, None).is_empty());
    }

    #[test]
    fn sorts_as_chosen() {
        let mut all = [steam("c"), steam("b"), steam("a")];
        (all[0].game.last_played, all[0].game.minutes) = (Some(9), Some(10));
        (all[1].game.last_played, all[1].game.minutes) = (Some(5), Some(90));
        let mut settings = Settings::default();
        assert_eq!(ids(&shown(&all, &settings, None)), ["c", "b", "a"]);
        settings.sort = Sort::ByName;
        assert_eq!(ids(&shown(&all, &settings, Some("c"))), ["a", "b", "c"]);
        settings.sort = Sort::MostPlayed;
        assert_eq!(ids(&shown(&all, &settings, None)), ["b", "c", "a"]);
    }

    #[test]
    fn a_new_find_starts_off_and_is_marked_once() {
        let mut first = [steam("a")];
        assert_eq!(mark(&mut first, None, true), 0);
        // It appears by itself, and the search is what tells it.
        let mut second = [steam("a"), program("b")];
        assert_eq!(mark(&mut second, Some(&first), false), 0);
        assert!(second[1].is_new && !second[0].is_new);
        assert!(!Settings::default().shows("b", second[1].is_from_steam()));
        let mut third = second.clone();
        assert_eq!(mark(&mut third, Some(&second), true), 1);
        assert!(third[1].is_new);
        let mut again = third.clone();
        assert_eq!(mark(&mut again, Some(&third), false), 0);
        assert!(again[1].is_new);
        assert_eq!(mark(&mut again, Some(&third), true), 0);
        assert!(!again[1].is_new);
    }

    #[test]
    fn a_program_in_the_folder_of_a_game_is_that_game() {
        let mut all = vec![steam("a"), program("b")];
        let other = Path::new(r"D:\Games\b\bin\other.exe");
        let found = recognize(other, &all).unwrap();
        assert_eq!(found.game.id, "b");
        assert_eq!(found.game.launch, Launch::Program(other.to_owned()));
        put(&mut all, found);
        assert_eq!(all.len(), 2);
        // Steam keeps opening its own.
        let found = recognize(Path::new(r"D:\Games\a\a.exe"), &all).unwrap();
        assert_eq!(found.game.launch, Launch::Steam(1));
        let alone = recognize(Path::new(r"D:\Other\c.exe"), &all).unwrap();
        put(&mut all, alone);
        assert_eq!(all.len(), 3);
    }
}
