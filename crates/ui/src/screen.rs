//! What each screen shows and what each button does on it.

use tv_core::carousel::LOOP_FROM;
use tv_core::game::Button::{self, A, B, Down, Left, Right, Up};
use tv_core::game::{Card, FromUi, Status, ToUi};
use tv_core::texts::Text;

/// What is on the screen. Games are given by their index.
#[derive(Clone, Debug, PartialEq)]
pub enum View {
    Home,
    Opening(usize),
    Menu {
        title: Text,
        body: Option<Text>,
        options: Vec<Text>,
        focused: usize,
    },
}

/// Where the user is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Place {
    #[default]
    Home,
    /// Watching the game of the moment open.
    Opening,
    Menu {
        menu: Menu,
        focused: usize,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Menu {
    Power,
    StillOpening,
    StillOpen,
    TimedOut,
}

/// The games, what happens to them and where the user is.
#[derive(Clone, Debug, Default)]
pub struct Screens {
    /// `None` until the agent sends them.
    games: Option<Vec<Card>>,
    selected: usize,
    status: Status,
    place: Place,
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

    /// Takes news from the agent. Those that are not about the games change nothing here.
    pub fn receive(&mut self, message: ToUi) {
        match message {
            ToUi::Games(games) => {
                let id = self.game().map(|game| game.id.clone());
                self.games = Some(games);
                self.selected = self.selected.min(self.games().len().saturating_sub(1));
                self.select(id.as_deref());
            }
            ToUi::Art { id, art } => {
                let games = self.games.iter_mut().flatten();
                games
                    .filter(|game| game.id == id)
                    .for_each(|game| game.art = art.clone());
            }
            ToUi::Status(status) => self.follow(status),
            ToUi::Ended(id) => {
                self.status = Status::Idle;
                self.place = Place::Home;
                self.select(Some(&id));
            }
            ToUi::Press(_) | ToUi::Controller(_) | ToUi::Front(_) => {}
        }
    }

    /// Acts on a button and returns what the agent must do, if anything.
    pub fn press(&mut self, button: Button) -> Option<FromUi> {
        match self.place {
            Place::Home if self.no_games() => (button == A).then_some(FromUi::Exit),
            Place::Home => self.press_home(button),
            Place::Opening => match (button, &self.status) {
                (A, Status::Running(id)) => Some(FromUi::Play(id.clone())),
                (B, _) => {
                    self.place = Place::Home;
                    None
                }
                _ => None,
            },
            Place::Menu { menu, focused } => {
                let options = self.options(menu);
                let focused = match button {
                    Up => focused.saturating_sub(1),
                    Down => (focused + 1).min(options.len() - 1),
                    A => return self.choose(&options[focused]),
                    B => return self.choose(&Text::Back),
                    Left | Right => focused,
                };
                self.place = Place::Menu { menu, focused };
                None
            }
        }
    }

    pub fn view(&self) -> View {
        match self.place {
            Place::Home if self.no_games() => View::Menu {
                title: Text::NoGames,
                body: None,
                options: vec![Text::ExitLauncher],
                focused: 0,
            },
            Place::Home => View::Home,
            Place::Opening => self.current().map_or(View::Home, View::Opening),
            Place::Menu { menu, focused } => {
                let current = self.current().map(|index| &self.games()[index]);
                let name = current.map(|game| game.name.clone()).unwrap_or_default();
                let (title, body) = match menu {
                    Menu::Power => (Text::WhatToDo, None),
                    Menu::StillOpening => (Text::StillOpening(name), Some(Text::WaitForIt)),
                    Menu::StillOpen => {
                        let other = self
                            .game()
                            .map(|game| game.name.clone())
                            .unwrap_or_default();
                        (Text::StillOpen(name), Some(Text::CloseBefore(other)))
                    }
                    Menu::TimedOut => {
                        let from_steam = current.is_some_and(|game| game.from_steam);
                        (
                            Text::DidNotOpen(name),
                            from_steam.then_some(Text::SteamMayAsk),
                        )
                    }
                };
                View::Menu {
                    title,
                    body,
                    options: self.options(menu),
                    focused,
                }
            }
        }
    }

    /// What to say under the selected game instead of the time played.
    pub fn note(&self) -> Option<Text> {
        let id = &self.game()?.id;
        match &self.status {
            Status::Opening(opening) if opening == id => Some(Text::Opening),
            Status::Running(running) if running == id => Some(Text::Running),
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

    fn no_games(&self) -> bool {
        self.games.as_ref().is_some_and(Vec::is_empty)
    }

    /// Index of the game of the moment.
    fn current(&self) -> Option<usize> {
        match &self.status {
            Status::Idle => None,
            Status::Opening(id) | Status::TimedOut(id) | Status::Running(id) => self.index(id),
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
        self.place = match (&self.status, self.place) {
            (Status::TimedOut(_), _) => Place::Menu {
                menu: Menu::TimedOut,
                focused: 0,
            },
            // The art stays behind the game until the interface is in front again.
            (Status::Running(_), Place::Opening) if !was_running => Place::Opening,
            (Status::Running(_), _) => Place::Home,
            (Status::Opening(_), place) => match place {
                Place::Menu {
                    menu: Menu::StillOpen | Menu::TimedOut,
                    ..
                } => Place::Home,
                other => other,
            },
            (
                Status::Idle,
                power @ Place::Menu {
                    menu: Menu::Power, ..
                },
            ) => power,
            (Status::Idle, _) => Place::Home,
        };
        let asks_for_it = matches!(self.status, Status::TimedOut(_) | Status::Running(_));
        if let Some(index) = self
            .current()
            .filter(|_| asks_for_it || self.place == Place::Opening)
        {
            self.selected = index;
        }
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
            Up | Down => {}
        }
        None
    }

    fn play_selected(&mut self) -> Option<FromUi> {
        let id = self.game()?.id.clone();
        match &self.status {
            Status::Running(running) if *running == id => return Some(FromUi::Play(id)),
            Status::Running(_) => {
                self.place = Place::Menu {
                    menu: Menu::StillOpen,
                    focused: 0,
                };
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

    fn options(&self, menu: Menu) -> Vec<Text> {
        let current = self.current().map(|index| &self.games()[index]);
        match menu {
            Menu::Power => vec![Text::ExitLauncher, Text::Cancel],
            Menu::StillOpening => vec![Text::SeeItOpening, Text::Cancel],
            Menu::StillOpen => {
                let name = current.map(|game| game.name.clone()).unwrap_or_default();
                vec![Text::ResumeGame(name), Text::Cancel]
            }
            Menu::TimedOut if current.is_some_and(|game| game.from_steam) => {
                vec![Text::OpenBigPicture, Text::TryAgain, Text::Back]
            }
            Menu::TimedOut => vec![Text::TryAgain, Text::Back],
        }
    }

    /// Acts on an option of a menu. All of them leave it.
    fn choose(&mut self, option: &Text) -> Option<FromUi> {
        self.place = Place::Home;
        let current = self.current();
        let id = current.map(|index| self.games()[index].id.clone());
        match option {
            Text::ExitLauncher => Some(FromUi::Exit),
            Text::OpenBigPicture => Some(FromUi::BigPicture),
            Text::TryAgain => id.map(|id| self.open(id)),
            Text::ResumeGame(_) => {
                self.selected = current?;
                id.map(FromUi::Play)
            }
            Text::SeeItOpening => {
                self.selected = current?;
                self.place = Place::Opening;
                None
            }
            _ => None,
        }
    }
}
#[cfg(test)]
mod tests {
    use tv_core::game::Art;

    use super::*;

    fn card(id: &str) -> Card {
        Card {
            id: id.into(),
            name: id.to_uppercase(),
            minutes: None,
            last_played: None,
            from_steam: id != "pc",
            art: Art::default(),
        }
    }

    /// The main screen with these games.
    fn with(ids: &[&str]) -> Screens {
        let mut screens = Screens::new();
        screens.receive(ToUi::Games(ids.iter().map(|id| card(id)).collect()));
        screens
    }

    fn opening(id: &str) -> ToUi {
        ToUi::Status(Status::Opening(id.into()))
    }

    fn running(id: &str) -> ToUi {
        ToUi::Status(Status::Running(id.into()))
    }

    fn press(screens: &mut Screens, buttons: &[Button]) -> Option<FromUi> {
        buttons
            .iter()
            .fold(None, |_, button| screens.press(*button))
    }

    /// The title and the options of the menu, and which one has the focus.
    #[track_caller]
    fn menu(screens: &Screens) -> (Text, Vec<Text>, usize) {
        match screens.view() {
            View::Menu {
                title,
                options,
                focused,
                ..
            } => (title, options, focused),
            other => panic!("{other:?} is not a menu"),
        }
    }

    #[test]
    fn the_row_loops_from_3_games_on() {
        let mut two = with(&["a", "b"]);
        press(&mut two, &[Left]);
        assert_eq!(two.selected(), 0);
        press(&mut two, &[Right, Right]);
        assert_eq!(two.selected(), 1);
        let mut three = with(&["a", "b", "c"]);
        press(&mut three, &[Left]);
        assert_eq!(three.selected(), 2);
        press(&mut three, &[Right]);
        assert_eq!(three.selected(), 0);
    }

    #[test]
    fn a_plays_and_b_goes_home() {
        let mut screens = with(&["a", "b"]);
        assert_eq!(
            press(&mut screens, &[Right, A]),
            Some(FromUi::Play("b".into()))
        );
        assert_eq!(screens.view(), View::Opening(1));
        assert_eq!(press(&mut screens, &[A]), None);
        assert_eq!(press(&mut screens, &[B]), None);
        assert_eq!(screens.view(), View::Home);
        assert_eq!(screens.note(), Some(Text::Opening));
        assert_eq!(screens.hint(), Text::SeeItOpening);
        assert_eq!(press(&mut screens, &[A]), None);
        assert_eq!(screens.view(), View::Opening(1));
    }

    #[test]
    fn b_on_the_main_screen_offers_to_exit() {
        let mut screens = with(&["a"]);
        press(&mut screens, &[B]);
        assert_eq!(
            menu(&screens),
            (Text::WhatToDo, vec![Text::ExitLauncher, Text::Cancel], 0)
        );
        press(&mut screens, &[Up, Down, Down]);
        assert_eq!(menu(&screens).2, 1);
        assert_eq!(press(&mut screens, &[A]), None);
        assert_eq!(screens.view(), View::Home);
        assert_eq!(press(&mut screens, &[B, B]), None);
        assert_eq!(screens.view(), View::Home);
        assert_eq!(press(&mut screens, &[B, A]), Some(FromUi::Exit));
    }

    #[test]
    fn another_game_waits_for_the_one_that_opens() {
        let mut screens = with(&["a", "b"]);
        screens.receive(opening("a"));
        assert_eq!(press(&mut screens, &[Right, A]), None);
        let options = vec![Text::SeeItOpening, Text::Cancel];
        assert_eq!(menu(&screens), (Text::StillOpening("A".into()), options, 0));
        press(&mut screens, &[A]);
        assert_eq!((screens.view(), screens.selected()), (View::Opening(0), 0));
        // The question goes away when it no longer makes sense.
        press(&mut screens, &[B, Right, A]);
        screens.receive(ToUi::Status(Status::Idle));
        assert_eq!(screens.view(), View::Home);
    }

    #[test]
    fn another_game_waits_for_the_one_that_runs() {
        let mut screens = with(&["a", "b"]);
        screens.receive(running("a"));
        assert_eq!(screens.note(), Some(Text::Running));
        assert_eq!(screens.hint(), Text::Resume);
        assert_eq!(press(&mut screens, &[Right, A]), None);
        let options = vec![Text::ResumeGame("A".into()), Text::Cancel];
        assert_eq!(menu(&screens), (Text::StillOpen("A".into()), options, 0));
        assert_eq!(press(&mut screens, &[A]), Some(FromUi::Play("a".into())));
        assert_eq!((screens.view(), screens.selected()), (View::Home, 0));
        assert_eq!(press(&mut screens, &[A]), Some(FromUi::Play("a".into())));
    }

    #[test]
    fn a_game_that_starts_to_run_closes_menus_and_keeps_its_art() {
        let mut screens = with(&["a", "b"]);
        press(&mut screens, &[A]);
        screens.receive(running("a"));
        assert_eq!(screens.view(), View::Opening(0));
        // Said again when the interface comes to the front, as the game is gone or minimized.
        screens.receive(running("a"));
        assert_eq!(screens.view(), View::Home);
        let mut screens = with(&["a", "b"]);
        press(&mut screens, &[A, B, Right, A]);
        screens.receive(running("a"));
        assert_eq!((screens.view(), screens.selected()), (View::Home, 0));
    }

    #[test]
    fn a_game_that_did_not_open_is_told_from_any_screen() {
        let mut screens = with(&["a", "b", "pc"]);
        press(&mut screens, &[A, B, Right, B]);
        screens.receive(ToUi::Status(Status::TimedOut("a".into())));
        assert_eq!(screens.selected(), 0);
        let options = vec![Text::OpenBigPicture, Text::TryAgain, Text::Back];
        assert_eq!(menu(&screens), (Text::DidNotOpen("A".into()), options, 0));
        let mut again = screens.clone();
        assert_eq!(
            press(&mut again, &[Down, A]),
            Some(FromUi::Play("a".into()))
        );
        assert_eq!(again.view(), View::Opening(0));
        assert_eq!(press(&mut screens, &[A]), Some(FromUi::BigPicture));
        assert_eq!(screens.view(), View::Home);
        // It can be tried again from the main screen too.
        assert_eq!(press(&mut screens, &[A]), Some(FromUi::Play("a".into())));

        screens.receive(ToUi::Status(Status::TimedOut("pc".into())));
        assert_eq!(menu(&screens).1, [Text::TryAgain, Text::Back]);
        let View::Menu { body, .. } = screens.view() else {
            unreachable!()
        };
        assert_eq!(body, None);
        press(&mut screens, &[Down, A]);
        assert_eq!(screens.view(), View::Home);
    }

    #[test]
    fn without_games_only_exit_is_left() {
        let mut screens = Screens::new();
        assert_eq!(screens.view(), View::Home);
        assert_eq!(press(&mut screens, &[A]), None);
        screens.receive(ToUi::Games(Vec::new()));
        assert_eq!(menu(&screens), (Text::NoGames, vec![Text::ExitLauncher], 0));
        assert_eq!(press(&mut screens, &[B]), None);
        assert_eq!(press(&mut screens, &[A]), Some(FromUi::Exit));
        screens.receive(ToUi::Games(vec![card("a")]));
        assert_eq!(screens.view(), View::Home);
    }

    #[test]
    fn the_end_of_a_game_selects_it() {
        let mut screens = with(&["a", "b", "c"]);
        press(&mut screens, &[Right, A]);
        screens.receive(running("b"));
        press(&mut screens, &[B, Right]);
        screens.receive(ToUi::Ended("b".into()));
        assert_eq!((screens.view(), screens.selected()), (View::Home, 1));
        assert_eq!(screens.note(), None);
    }

    #[test]
    fn news_keep_the_selected_game() {
        let mut screens = with(&["a", "b", "c"]);
        press(&mut screens, &[Right]);
        screens.receive(ToUi::Games(["c", "a", "b"].map(card).into()));
        assert_eq!(screens.selected(), 2);
        let art = Art {
            color: [1, 2, 3],
            ..Art::default()
        };
        screens.receive(ToUi::Art {
            id: "b".into(),
            art: art.clone(),
        });
        assert_eq!((screens.selected(), &screens.games()[2].art), (2, &art));
        // One that is gone leaves the place to another.
        screens.receive(ToUi::Games(vec![card("a")]));
        assert_eq!(screens.selected(), 0);
    }
}
