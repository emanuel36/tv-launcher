//! What the launcher can show. Threads find it, so that the main loop never waits for a disk.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;

use tv_core::game::{Card, Entry, Found, Game, Launch, ToUi};
use tv_core::settings::{Settings, Sort};
use tv_core::steam;

use super::{Event, Launcher, Options, log_name};
use crate::art::Library;
use crate::folder_games::{self, FolderGame};
use crate::processes::{Place, is_inside, real_path};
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
    /// Its folder is in a place only for games, so everything in it is of this game.
    owns_folder: bool,
    /// Programs of others in its folder, which are not followed nor closed with it.
    others: Vec<PathBuf>,
    /// The user added it by hand, so it is there even without the games of Steam.
    is_by_hand: bool,
    /// It was not there when the launcher started, and whether a search already told it.
    is_new: bool,
    is_told: bool,
}

impl Listed {
    /// `is_game` is for one of a place only for games.
    fn new(found: FolderGame, is_game: bool) -> Self {
        Self {
            game: found.game,
            names: found.names,
            is_game,
            owns_folder: is_game,
            others: Vec::new(),
            is_by_hand: false,
            is_new: false,
            is_told: false,
        }
    }

    /// What it opens, if it is not up to Steam.
    fn program(&self) -> Option<&PathBuf> {
        match &self.game.launch {
            Launch::Program(program) => Some(program),
            Launch::Steam(_) => None,
        }
    }

    fn is_from_steam(&self) -> bool {
        matches!(self.game.launch, Launch::Steam(_))
    }

    /// Whether the settings of the games of Steam decide if it is there.
    fn follows_steam(&self) -> bool {
        self.is_from_steam() && !self.is_by_hand
    }

    /// Whether its name may go to the store when the user only looks at it.
    fn may_search(&self) -> bool {
        self.owns_folder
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
    /// What a program is. It comes again when its images were looked for.
    Program {
        path: PathBuf,
        listed: Box<Listed>,
        is_added: bool,
        is_searched: bool,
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
    separate(&mut all);
    all
}

/// Tells each program which ones in its folder are of others.
fn separate(all: &mut [Listed]) {
    let programs: Vec<PathBuf> = all.iter().filter_map(Listed::program).cloned().collect();
    for listed in all.iter_mut().filter(|it| !it.owns_folder) {
        let Some(own) = listed.program().cloned() else {
            continue;
        };
        let is_other = |it: &&PathBuf| **it != own && is_inside(&listed.game.folder, it);
        listed.others = programs.iter().filter(is_other).cloned().collect();
    }
}

/// The place of the game that a program belongs to, or of the program itself.
fn owner(all: &[Listed], program: &Path) -> Option<usize> {
    all.iter().position(|listed| {
        let is_same = listed.program().is_some_and(|it| is_inside(it, program));
        is_same || (listed.owns_folder && is_inside(&listed.game.folder, program))
    })
}

/// A program chosen by hand. In the folder of a game it is that game, which it opens from now on.
fn recognize(program: &Path, all: &[Listed]) -> Option<Listed> {
    let Some(index) = owner(all, program) else {
        return programs::game(program, None).map(|found| Listed {
            owns_folder: false,
            is_by_hand: true,
            ..Listed::new(found, true)
        });
    };
    let mut listed = all[index].clone();
    (listed.is_game, listed.is_by_hand) = (true, true);
    if let Launch::Program(launch) = &mut listed.game.launch {
        *launch = program.to_owned();
    }
    Some(listed)
}

/// Keeps a program that the user added. The last one of a game is the one that it opens.
fn keep(settings: &mut Settings, id: &str, path: &Path) {
    settings.chosen.insert(id.to_owned(), true);
    settings.is_set_up = true;
    settings.added.retain(|it| it != path);
    settings.added.push(path.to_owned());
}

/// Where the games are. The other programs of the user are not games, such as a browser.
fn game_folders(all: &[Listed], settings: &Settings, current: Option<&str>) -> Vec<PathBuf> {
    let is_game = |it: &&Listed| {
        let is_current = Some(it.game.id.as_str()) == current;
        it.is_game || is_current || settings.shows(&it.game.id, it.follows_steam())
    };
    let games = all.iter().filter(is_game);
    games.map(|it| real_path(&it.game.folder)).collect()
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
        .filter(|it| is_current(it) || settings.shows(&it.game.id, it.follows_steam()))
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

    /// What belongs to a game.
    pub(super) fn place(&self, game: &Game) -> Place {
        let listed = self.all.iter().find(|it| it.game.id == game.id);
        Place::new(&game.folder, listed.map_or(&[], |it| &it.others))
    }

    pub(super) fn game_folders(&self) -> Vec<PathBuf> {
        let current = self.current.as_ref().map(|game| game.id.as_str());
        game_folders(&self.all, &self.tv.settings, current)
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
                is_searched,
            } => {
                let card = self.card(&listed);
                self.send(&ToUi::Recognized {
                    path,
                    card,
                    is_searched,
                });
            }
            Brought::Program { path, listed, .. } => {
                let id = listed.game.id.clone();
                self.log(format!("added {}", log_name(&id)));
                let program = path.clone();
                self.change(move |settings| keep(settings, &id, &program));
                put(&mut self.all, (*listed).clone());
                separate(&mut self.all);
                self.send_games();
                let card = self.card(&listed);
                self.send(&ToUi::Added { path, card });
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
        let is_off = |it: &&Listed| it.follows_steam() && !settings.steam;
        let mut found: Vec<&Listed> = self.all.iter().filter(|it| !is_off(it)).collect();
        found.sort_by_cached_key(|it| steam::order(&it.game, Sort::LastPlayed));
        let found = found.into_iter().map(|it| Found {
            card: self.card(it),
            is_shown: settings.shows(&it.game.id, it.follows_steam()),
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
            listed.is_game |= settings.shows(&listed.game.id, listed.follows_steam());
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

/// Starts the threads that find out what a program is and that look for its images. The store takes
/// long, and what the user adds does not wait for it. Each has its own library.
pub(super) fn start_programs(
    [library, searcher]: [Library; 2],
    sender: Sender<Event>,
) -> Sender<Program> {
    let (programs, received) = channel();
    let (searches, wanted) = channel::<(PathBuf, Listed)>();
    let answers = sender.clone();
    thread::spawn(move || {
        while let Ok(first) = wanted.recv() {
            // The user already left the others behind.
            let (path, listed) = wanted.try_iter().last().unwrap_or(first);
            searcher.prepare(&listed.game, &listed.names);
            let _ = answers.send(Event::Brought(Brought::Program {
                path,
                listed: Box::new(listed),
                is_added: false,
                is_searched: true,
            }));
        }
    });
    thread::spawn(move || {
        while let Ok(program) = received.recv() {
            let program = latest(program, &received);
            if let Some(search) = look_into(&library, program, &sender) {
                let _ = searches.send(search);
            }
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

/// Tells what a program is, and returns it if its images are still to be looked for. The ones of
/// what was added come with those of the others.
fn look_into(
    library: &Library,
    program: Program,
    sender: &Sender<Event>,
) -> Option<(PathBuf, Listed)> {
    let Program {
        path,
        is_added,
        all,
    } = program;
    let listed = recognize(&path, &all)?;
    make_icon(library, &listed);
    let is_due = library.is_due(&listed.game);
    let _ = sender.send(Event::Brought(Brought::Program {
        path: path.clone(),
        listed: Box::new(listed.clone()),
        is_added,
        is_searched: !is_due,
    }));
    (!is_added && is_due && listed.may_search()).then_some((path, listed))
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
        assert!(!Settings::default().shows("b", second[1].follows_steam()));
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

    /// Adds a program by hand to what is known.
    fn add(all: &mut Vec<Listed>, program: &str) -> String {
        let listed = recognize(Path::new(program), all).unwrap();
        let id = listed.game.id.clone();
        put(all, listed);
        separate(all);
        id
    }

    #[test]
    fn programs_that_share_a_folder_know_each_other() {
        let mut all = vec![program("b")];
        let doom = add(&mut all, r"D:\Retro\Doom\doom.exe");
        assert_eq!(all[1].game.folder, Path::new(r"D:\Retro\Doom"));
        let quake = add(&mut all, r"D:\Retro\Doom\quake.exe");
        assert_ne!(doom, quake);
        let opens = |listed: &Listed| match &listed.game.launch {
            Launch::Program(program) => program.clone(),
            Launch::Steam(_) => unreachable!(),
        };
        assert_eq!(all.len(), 3);
        assert_eq!(opens(&all[1]), Path::new(r"D:\Retro\Doom\doom.exe"));
        assert_eq!(all[1].others, [opens(&all[2])]);
        assert_eq!(all[2].others, [opens(&all[1])]);
        assert!(all[0].others.is_empty());
    }

    #[test]
    fn a_program_below_is_of_another() {
        let mut all = Vec::new();
        add(&mut all, r"D:\Retro\Doom\doom.exe");
        add(&mut all, r"D:\Retro\Doom\tools\quake.exe");
        assert_eq!(all[0].others, [Path::new(r"D:\Retro\Doom\tools\quake.exe")]);
        assert!(all[1].others.is_empty());
    }

    #[test]
    fn the_last_program_added_is_the_one_that_opens() {
        let mut settings = Settings::default();
        let [first, second] = [r"D:\Games\b\1.exe", r"D:\Games\b\2.exe"].map(Path::new);
        for path in [first, second, first] {
            keep(&mut settings, "b", path);
        }
        assert_eq!(settings.added, [second, first]);
        assert_eq!(settings.chosen.get("b"), Some(&true));
    }

    #[test]
    fn a_steam_game_added_by_hand_is_there_without_steam() {
        let mut all = vec![steam("a"), steam("b")];
        assert_eq!(add(&mut all, r"D:\Games\a\a.exe"), "a");
        let mut settings = Settings {
            steam: false,
            ..Settings::default()
        };
        keep(&mut settings, "a", Path::new(r"D:\Games\a\a.exe"));
        assert_eq!(ids(&shown(&all, &settings, None)), ["a"]);
        // It can still be taken out.
        settings.chosen.insert("a".into(), false);
        assert!(shown(&all, &settings, None).is_empty());
    }

    #[test]
    fn the_running_game_is_always_a_game() {
        let mut all = [program("a"), program("b")];
        all.iter_mut().for_each(|it| it.is_game = false);
        let settings = Settings::default();
        assert!(game_folders(&all, &settings, None).is_empty());
        let folders = game_folders(&all, &settings, Some("b"));
        assert_eq!(folders, [Path::new(r"D:\Games\b")]);
    }

    #[test]
    fn only_looking_at_a_program_keeps_its_name_here() {
        let data = std::env::temp_dir().join(format!("tv-look-{}", std::process::id()));
        let library = Library::new(data, None, Box::new(crate::store::Offline));
        let (sender, brought) = channel();
        let look = |path: &str, is_added| {
            let program = Program {
                path: path.into(),
                is_added,
                all: vec![program("b")],
            };
            look_into(&library, program, &sender).is_some()
        };
        assert!(!look(r"D:\Other\private.exe", false));
        assert!(!look(r"D:\Other\private.exe", true));
        assert!(look(r"D:\Games\b\game.exe", false));
        // The answer comes before any search.
        assert_eq!(brought.try_iter().count(), 3);
    }
}
