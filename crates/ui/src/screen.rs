//! What each screen shows and what each button does on it.

mod add;
mod choose;
mod menus;
mod settings;
#[cfg(test)]
mod tests;

use std::path::PathBuf;

use tv_core::battery::Pad;
use tv_core::carousel::LOOP_FROM;
use tv_core::displays::{Abilities, Picture};
use tv_core::game::Button::{self, A, B, Left, Right, View as ViewButton, X};
use tv_core::game::{Card, Found, FromUi, Section, Status, Stuck, ToUi};
use tv_core::labels::Label;
use tv_core::rows::Row;
use tv_core::settings::Settings;
use tv_core::texts::Text;

use self::add::Browse;
pub use self::add::{Item, Seen};
use self::choose::Grid;
pub use self::choose::{COLUMNS, Tally};
use self::menus::Menu;
pub use self::settings::{Line, Title, Value};

/// What is on the screen. Games are given by their index.
#[derive(Clone, Debug, PartialEq)]
pub enum View {
    Home,
    Opening(usize),
    Closing(usize),
    Menu {
        title: Text,
        body: Option<Text>,
        options: Vec<Text>,
        focused: usize,
    },
    /// The settings, or the screens that they open, which have a title.
    Settings {
        category: Label,
        /// The focus is on the tabs, and not on a line.
        on_tabs: bool,
        title: Option<Title>,
        /// Under the rows.
        note: Option<Label>,
        lines: Vec<Line>,
        focused: usize,
    },
    /// The grid. `listed` are indexes of what was found, and `focused` is one of `listed`.
    Choose {
        tab: usize,
        listed: Vec<usize>,
        focused: usize,
        tally: Tally,
    },
    Searching,
    /// The folders of the PC.
    Add {
        path: Option<PathBuf>,
        items: Vec<Item>,
        focused: usize,
        recognized: Option<Seen>,
    },
    Added(Box<Seen>),
    /// The card with what is known of each controller.
    Pads,
}

/// Where the user is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Place {
    #[default]
    Home,
    /// Watching the game of the moment open.
    Opening,
    /// Watching it close.
    Closing,
    Menu {
        menu: Menu,
        focused: usize,
    },
    Settings {
        row: usize,
        on_tabs: bool,
    },
    Displays {
        focused: usize,
    },
    /// The page of the display at this place of the list.
    Display {
        at: usize,
        focused: usize,
    },
    Choose(Grid),
    Searching,
    Add,
    Added,
    Pads,
}

/// The games, what happens to them and where the user is.
#[derive(Clone, Debug, Default)]
pub struct Screens {
    /// `None` until the agent sends them.
    games: Option<Vec<Card>>,
    selected: usize,
    status: Status,
    place: Place,
    /// The focus of the menu that is there while no game is shown.
    empty: usize,
    settings: Settings,
    /// Whether the settings are those of the agent already.
    has_settings: bool,
    /// The user has not seen yet that the settings were lost.
    lost_settings: bool,
    /// What each display that is connected can show.
    connected: Vec<Abilities>,
    /// The picture on the page of a display, which is only applied when the user says so.
    draft: Picture,
    /// The display and the row where it was.
    applied: (usize, usize),
    /// How long the new picture stays without an answer.
    seconds: u32,
    /// The display did not accept it, and the user has not pressed a button since.
    is_refused: bool,
    /// Everything that can be shown. `None` until the agent sends it.
    found: Option<Vec<Found>>,
    tally: Option<Tally>,
    /// The grid was opened by the first use, and the user went on from it.
    from_first: bool,
    browse: Browse,
    added: Option<Seen>,
    pads: Vec<Pad>,
}

impl Screens {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn games(&self) -> &[Card] {
        self.games.as_deref().unwrap_or_default()
    }

    /// Index of the selected game, or 0 without games.
    pub fn selected(&self) -> usize {
        self.selected
    }

    pub fn status(&self) -> &Status {
        &self.status
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    pub fn lost_settings(&self) -> bool {
        self.lost_settings
    }

    pub fn pads(&self) -> &[Pad] {
        &self.pads
    }

    /// Takes news from the agent, and returns what to ask it because of them. Those that are not
    /// about the screens change nothing here.
    pub fn receive(&mut self, message: ToUi) -> Option<FromUi> {
        match message {
            ToUi::Games(games) => {
                let id = self.game().map(|game| game.id.clone());
                self.games = Some(games);
                self.selected = self.selected.min(self.games().len().saturating_sub(1));
                self.select(id.as_deref());
            }
            ToUi::Art { id, art } => {
                let games = self.games.iter_mut().flatten();
                let found = self.found.iter_mut().flatten().map(|found| &mut found.card);
                let seen = self.browse.seen_mut().into_iter().chain(&mut self.added);
                let seen = seen.filter(|seen| seen.card.id == id).map(|seen| {
                    // The agent only sends them after looking for them.
                    seen.is_searched = true;
                    &mut seen.card
                });
                games
                    .chain(found)
                    .chain(seen)
                    .filter(|game| game.id == id)
                    .for_each(|game| game.art = art.clone());
            }
            ToUi::Status(status) => self.follow(status),
            ToUi::Ended(id) => {
                self.status = Status::Idle;
                self.place = Place::Home;
                self.select(Some(&id));
            }
            ToUi::Paused => {
                if matches!(self.status, Status::Running(_)) {
                    self.open_menu(Menu::Paused);
                }
            }
            ToUi::GoTo(section) => return self.go_to(section),
            ToUi::Pads(pads) => {
                self.pads = pads;
                self.leave_lost_row();
            }
            ToUi::Settings(settings) => {
                (self.settings, self.has_settings) = (*settings, true);
                self.start_first_use();
            }
            ToUi::SettingsLost => self.lost_settings = true,
            ToUi::Connected(displays) => self.connected = displays,
            ToUi::Trial(seconds) => self.ask_picture(seconds),
            ToUi::PictureRefused => {
                self.forget_draft();
                self.is_refused = true;
            }
            ToUi::Found(found) => {
                self.take_found(found);
                self.start_first_use();
            }
            ToUi::Searched(count) => {
                if self.place == Place::Searching {
                    self.show_grid(None);
                    self.tally = Some(Tally::New(count));
                }
            }
            ToUi::Folder { path, entries } => return self.take_folder(path, entries),
            ToUi::Recognized {
                path,
                card,
                is_searched,
            } => self.take_recognized(path, Seen { card, is_searched }),
            ToUi::Added { path, card } => self.take_added(path, card),
            ToUi::Press(_) | ToUi::Front(_) | ToUi::Call => {}
        }
        None
    }

    /// Opens a screen that the user asked for outside the interface.
    fn go_to(&mut self, section: Section) -> Option<FromUi> {
        // They are about a game that closes, and ask for an answer first.
        let is_asking = matches!(
            self.place,
            Place::Closing
                | Place::Menu {
                    menu: Menu::NotClosed(_) | Menu::Picture,
                    ..
                }
        );
        if is_asking {
            return None;
        }
        let is_first = self.has_settings && !self.settings.is_set_up;
        match section {
            Section::Settings => {
                // Whoever goes there knows the way to the grid.
                let answer = is_first.then(|| self.finish_first_use()).flatten();
                self.open_settings(Row::ALL[0]);
                answer
            }
            Section::ChooseGames => {
                self.from_first = is_first;
                self.show_grid(None);
                None
            }
        }
    }

    /// The Xbox button, or Menu and View, with the launcher in front.
    pub fn call(&mut self) -> Option<FromUi> {
        match self.place {
            Place::Home
            | Place::Opening
            | Place::Closing
            | Place::Menu {
                menu: Menu::NotClosed(Stuck::Frozen) | Menu::Picture,
                ..
            } => None,
            Place::Menu {
                menu: Menu::Paused | Menu::NotClosed(_),
                ..
            } => self.see_the_game(),
            Place::Menu { .. } if matches!(self.status, Status::Opening(_)) => None,
            Place::Choose(Grid { is_first: true, .. }) => self.finish_first_use(),
            Place::Searching | Place::Add | Place::Added if self.from_first => {
                self.finish_first_use()
            }
            _ => {
                self.place = Place::Home;
                None
            }
        }
    }

    /// Acts on a button and returns what the agent must do, if anything.
    pub fn press(&mut self, button: Button) -> Option<FromUi> {
        self.is_refused = false;
        // Whoever only moves the focus may still be reading.
        self.lost_settings &= !matches!(button, A | B | X | Button::Menu | Button::View);
        match self.place() {
            Place::Home => return self.press_home(button),
            Place::Opening => match (button, &self.status) {
                (A, Status::Running(id)) => return Some(FromUi::Play(id.clone())),
                (B, _) => self.place = Place::Home,
                _ => {}
            },
            Place::Closing => {}
            Place::Menu { menu, focused } => {
                let answer = self.press_menu(menu, focused, button);
                if let Place::Menu {
                    menu: Menu::Empty,
                    focused,
                } = self.place
                {
                    (self.place, self.empty) = (Place::Home, focused);
                }
                return answer;
            }
            Place::Settings { row, on_tabs: true } => self.press_tabs(row, button),
            Place::Settings { row, .. } => return self.press_settings(row, button),
            Place::Displays { focused } => return self.press_displays(focused, button),
            Place::Display { at, focused } => return self.press_display(at, focused, button),
            Place::Choose(grid) => return self.press_choose(grid, button),
            Place::Searching => {
                if button == B {
                    self.show_grid(None);
                }
            }
            Place::Add => return self.press_add(button),
            Place::Added => return self.press_added(button),
            Place::Pads => {
                if matches!(button, A | B | ViewButton) {
                    self.place = Place::Home;
                }
            }
        }
        None
    }

    pub fn view(&self) -> View {
        match self.place() {
            Place::Home => View::Home,
            Place::Opening => self.current().map_or(View::Home, View::Opening),
            Place::Closing => self.current().map_or(View::Home, View::Closing),
            Place::Menu { menu, focused } => self.view_menu(menu, focused),
            Place::Settings { row, on_tabs } => self.view_settings(row, on_tabs),
            Place::Displays { focused } => self.view_displays(focused),
            Place::Display { at, focused } => self.view_display(at, focused),
            Place::Choose(grid) => self.view_choose(grid),
            Place::Searching => View::Searching,
            Place::Add => self.view_add(),
            Place::Added => match &self.added {
                Some(seen) => View::Added(Box::new(seen.clone())),
                None => View::Home,
            },
            Place::Pads => View::Pads,
        }
    }

    /// Where the user is. Without games, a menu takes the place of the main screen.
    fn place(&self) -> Place {
        let no_games = self.games.as_ref().is_some_and(Vec::is_empty);
        match self.place {
            Place::Home if no_games => Place::Menu {
                menu: Menu::Empty,
                focused: self.empty,
            },
            place => place,
        }
    }

    /// Opens the grid by itself, once, when there is something to choose.
    fn start_first_use(&mut self) {
        let is_new = self.has_settings && !self.settings.is_set_up && !self.found().is_empty();
        if is_new && self.place == Place::Home && self.status == Status::Idle {
            self.from_first = true;
            self.show_grid(None);
        }
    }

    /// What to say under the selected game instead of the time played.
    pub fn note(&self) -> Option<Text> {
        let id = &self.game()?.id;
        match &self.status {
            Status::Opening(opening) if opening == id => Some(Text::Opening),
            Status::Running(running) | Status::Closing(running) | Status::Stuck(running, _)
                if running == id =>
            {
                Some(Text::Running)
            }
            _ => None,
        }
    }

    /// What A does on the main screen.
    pub fn hint(&self) -> Text {
        match self.note() {
            Some(Text::Opening) => Text::SeeItOpening,
            Some(_) => Text::Resume,
            None => Text::Play,
        }
    }

    fn game(&self) -> Option<&Card> {
        self.games().get(self.selected)
    }

    /// Index of the game of the moment.
    fn current(&self) -> Option<usize> {
        match &self.status {
            Status::Idle => None,
            Status::Opening(id)
            | Status::TimedOut(id)
            | Status::Running(id)
            | Status::Closing(id)
            | Status::Stuck(id, _) => self.index(id),
        }
    }

    fn index(&self, id: &str) -> Option<usize> {
        self.games().iter().position(|game| game.id == id)
    }

    fn select(&mut self, id: Option<&str>) {
        if let Some(index) = id.and_then(|id| self.index(id)) {
            self.selected = index;
        }
    }

    /// Takes the state of the game of the moment and leaves the screens that it makes wrong.
    fn follow(&mut self, status: Status) {
        let was_running = matches!(self.status, Status::Running(_));
        self.status = status;
        let menu = match self.place {
            Place::Menu { menu, .. } => Some(menu),
            _ => None,
        };
        match &self.status {
            Status::TimedOut(_) => self.open_menu(Menu::TimedOut),
            Status::Closing(_) => self.place = Place::Closing,
            Status::Stuck(_, why) => {
                let new = Menu::NotClosed(*why);
                if menu != Some(new) {
                    self.open_menu(new);
                }
            }
            Status::Running(_) => {
                let stays = match self.place {
                    // The art stays behind the game until the interface is in front again.
                    Place::Opening => !was_running,
                    Place::Menu { .. } => {
                        was_running && !matches!(menu, Some(Menu::TimedOut | Menu::NotClosed(_)))
                    }
                    Place::Home | Place::Closing => false,
                    _ => was_running,
                };
                if !stays {
                    self.place = Place::Home;
                }
            }
            // The one that opens after another closed is watched from the start.
            Status::Opening(_) => match (self.place, menu) {
                (Place::Closing, _) | (_, Some(Menu::NotClosed(_))) => self.place = Place::Opening,
                (_, Some(Menu::OtherRuns | Menu::TimedOut | Menu::Paused | Menu::ConfirmClose)) => {
                    self.place = Place::Home;
                }
                _ => {}
            },
            Status::Idle => {
                let is_about_it = match self.place {
                    Place::Opening | Place::Closing => true,
                    Place::Menu { menu, .. } => {
                        !matches!(menu, Menu::Power | Menu::Options | Menu::Picture)
                    }
                    _ => false,
                };
                if is_about_it {
                    self.place = Place::Home;
                }
            }
        }
        let asks_for_it = !matches!(self.status, Status::Idle | Status::Opening(_));
        if let Some(index) = self
            .current()
            .filter(|_| asks_for_it || self.place == Place::Opening)
            // The other game is part of the question, so it stays selected.
            .filter(|_| {
                !matches!(
                    self.place,
                    Place::Menu {
                        menu: Menu::OtherRuns,
                        ..
                    }
                )
            })
        {
            self.selected = index;
        }
    }

    /// Goes back to the game of the moment, which the agent puts in front.
    fn see_the_game(&mut self) -> Option<FromUi> {
        self.place = Place::Home;
        self.selected = self.current()?;
        Some(FromUi::Play(self.game()?.id.clone()))
    }

    /// Shows the game closing at once, without waiting for the agent to confirm it.
    fn close(&mut self, how: FromUi) -> Option<FromUi> {
        self.selected = self.current()?;
        self.status = Status::Closing(self.game()?.id.clone());
        self.place = Place::Closing;
        Some(how)
    }

    fn press_home(&mut self, button: Button) -> Option<FromUi> {
        let count = self.games().len();
        match button {
            Left | Right if count >= LOOP_FROM => {
                let step = if button == Right { 1 } else { count - 1 };
                self.selected = (self.selected + step) % count;
            }
            Left => self.selected = self.selected.saturating_sub(1),
            Right => self.selected = (self.selected + 1).min(count.saturating_sub(1)),
            A => return self.play_selected(),
            B => {
                self.place = Place::Menu {
                    menu: Menu::Power,
                    focused: 0,
                }
            }
            X if count > 0 => self.open_menu(Menu::Options),
            Button::Menu => self.open_settings(Row::ALL[0]),
            ViewButton => self.place = Place::Pads,
            _ => {}
        }
        None
    }

    fn play_selected(&mut self) -> Option<FromUi> {
        let id = self.game()?.id.clone();
        match &self.status {
            Status::Running(running) | Status::Closing(running) | Status::Stuck(running, _) => {
                if *running == id {
                    return Some(FromUi::Play(id));
                }
                self.open_menu(Menu::OtherRuns);
            }
            Status::Opening(opening) if *opening == id => self.place = Place::Opening,
            Status::Opening(_) => {
                self.place = Place::Menu {
                    menu: Menu::StillOpening,
                    focused: 0,
                };
            }
            Status::Idle | Status::TimedOut(_) => return Some(self.open(id)),
        }
        None
    }

    /// Shows the game opening at once, without waiting for the agent to confirm it.
    fn open(&mut self, id: String) -> FromUi {
        self.status = Status::Opening(id.clone());
        self.place = Place::Opening;
        FromUi::Play(id)
    }
}
