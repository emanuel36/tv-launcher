//! Going through the folders of the PC to add a game by hand.

use std::path::{Path, PathBuf};

use tv_core::game::Button::{self, A, B, Down, Up};
use tv_core::game::{Card, Entry, FromUi, Kind};

use super::{Place, Screens, View};

/// The folder on the screen.
#[derive(Clone, Debug, Default)]
pub struct Browse {
    /// `None` for the list of drives.
    path: Option<PathBuf>,
    /// `None` until the agent sends them.
    entries: Option<Vec<Entry>>,
    /// The folder that has the focus when the list arrives, after going up from it.
    from: Option<PathBuf>,
    focused: usize,
    /// What the agent recognized in a program.
    recognized: Option<(PathBuf, Seen)>,
    /// The program that is being added.
    adding: Option<PathBuf>,
}

/// What is known of a program.
#[derive(Clone, Debug, PartialEq)]
pub struct Seen {
    pub card: Card,
    /// Its images were looked for in the store, so one without them has none.
    pub is_searched: bool,
}

/// A line of the list.
#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    Previous,
    Entry(Entry),
}

impl Browse {
    /// What was recognized, if anything.
    pub fn seen_mut(&mut self) -> Option<&mut Seen> {
        self.recognized.as_mut().map(|(_, seen)| seen)
    }

    fn items(&self) -> Vec<Item> {
        let previous = self.path.is_some().then_some(Item::Previous);
        let entries = self.entries.iter().flatten().cloned().map(Item::Entry);
        previous.into_iter().chain(entries).collect()
    }

    /// The program with the focus, if it can be added.
    fn program(&self) -> Option<PathBuf> {
        match self.items().into_iter().nth(self.focused)? {
            Item::Entry(Entry {
                path,
                kind: Kind::Game | Kind::Program,
                ..
            }) => Some(path),
            _ => None,
        }
    }
}

impl Screens {
    /// Goes to a folder, or to the drives without one. `from` is the folder that was left.
    pub(super) fn browse(&mut self, path: Option<PathBuf>, from: Option<PathBuf>) -> FromUi {
        self.place = Place::Add;
        self.browse = Browse {
            path: path.clone(),
            from,
            ..Browse::default()
        };
        FromUi::Browse(path)
    }

    /// Takes the content of a folder, unless the user is already in another one.
    pub(super) fn take_folder(
        &mut self,
        path: Option<PathBuf>,
        entries: Vec<Entry>,
    ) -> Option<FromUi> {
        if self.place != Place::Add || self.browse.path != path {
            return None;
        }
        self.browse.entries = Some(entries);
        let items = self.browse.items();
        let from = self.browse.from.take();
        let is_from =
            |item: &Item| matches!(item, Item::Entry(it) if Some(&it.path) == from.as_ref());
        let first = usize::from(path.is_some()).min(items.len().saturating_sub(1));
        self.browse.focused = items.iter().position(is_from).unwrap_or(first);
        self.look()
    }

    /// Asks what the program with the focus is.
    fn look(&mut self) -> Option<FromUi> {
        let program = self.browse.program()?;
        let is_known = matches!(&self.browse.recognized, Some((path, _)) if *path == program);
        (!is_known).then_some(FromUi::Look(program))
    }

    pub(super) fn take_recognized(&mut self, path: PathBuf, seen: Seen) {
        self.browse.recognized = Some((path, seen));
    }

    /// Takes a game that was added, unless the user went on to something else.
    pub(super) fn take_added(&mut self, path: PathBuf, card: Card) {
        if self.place == Place::Add && self.browse.adding.as_ref() == Some(&path) {
            let is_searched = false;
            self.added = Some(Seen { card, is_searched });
            self.place = Place::Added;
        }
    }

    pub(super) fn press_add(&mut self, button: Button) -> Option<FromUi> {
        let items = self.browse.items();
        match button {
            Up => self.browse.focused = self.browse.focused.saturating_sub(1),
            Down => {
                let last = items.len().saturating_sub(1);
                self.browse.focused = (self.browse.focused + 1).min(last);
            }
            A => {
                return match items.into_iter().nth(self.browse.focused)? {
                    Item::Previous => self.go_up(),
                    Item::Entry(Entry { path, kind, .. }) => match kind {
                        Kind::Folder => Some(self.browse(Some(path), None)),
                        Kind::Game | Kind::Program => self.add(path),
                        Kind::Uninstaller => None,
                    },
                };
            }
            B => return self.go_up(),
            _ => return None,
        }
        self.look()
    }

    fn add(&mut self, path: PathBuf) -> Option<FromUi> {
        let is_on_its_way = self.browse.adding.as_ref() == Some(&path);
        self.browse.adding = Some(path.clone());
        (!is_on_its_way).then_some(FromUi::Add(path))
    }

    fn go_up(&mut self) -> Option<FromUi> {
        let Some(path) = self.browse.path.clone() else {
            self.show_grid(None);
            return None;
        };
        let parent = path.parent().map(Path::to_owned);
        Some(self.browse(parent, Some(path)))
    }

    pub(super) fn press_added(&mut self, button: Button) -> Option<FromUi> {
        let id = self.added.as_ref()?.card.id.clone();
        match button {
            A => {
                // Whoever plays is done with choosing. The agent knows, as it added the program.
                (self.settings.is_set_up, self.from_first) = (true, false);
                if !self.games().iter().any(|game| game.id == id) {
                    self.show_grid(Some(&id));
                    return None;
                }
                self.place = Place::Home;
                self.select(Some(&id));
                self.play_selected()
            }
            B => {
                self.show_grid(Some(&id));
                None
            }
            _ => None,
        }
    }

    pub(super) fn view_add(&self) -> View {
        let program = self.browse.program();
        let recognized = self.browse.recognized.as_ref();
        View::Add {
            path: self.browse.path.clone(),
            items: self.browse.items(),
            focused: self.browse.focused,
            recognized: recognized
                .filter(|(path, _)| Some(path) == program.as_ref())
                .map(|(_, seen)| seen.clone()),
        }
    }
}
