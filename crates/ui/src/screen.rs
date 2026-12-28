//! What each screen shows and what each button does on it.

use tv_core::carousel::LOOP_FROM;
use tv_core::game::Button::{self, A, B, Down, Left, Right, Up};
use tv_core::game::{Card, FromUi, Status, Stuck, ToUi};
use tv_core::texts::Text;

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
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Menu {
    Power,
    StillOpening,
    TimedOut,
    /// The user came back from the running game.
    Paused,
    ConfirmClose,
    /// Another game was asked for while one runs.
    OtherRuns,
    /// The game did not close, for this reason.
    NotClosed(Stuck),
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
            ToUi::Paused => {
                if matches!(self.status, Status::Running(_)) {
                    self.open_menu(Menu::Paused);
                }
            }
            ToUi::Press(_) | ToUi::Controller(_) | ToUi::Front(_) | ToUi::Call => {}
        }
    }

    /// The Xbox button, or Menu and View, with the launcher in front.
    pub fn call(&mut self) -> Option<FromUi> {
        match self.place {
            Place::Home
            | Place::Opening
            | Place::Closing
            | Place::Menu {
                menu: Menu::NotClosed(Stuck::Frozen),
                ..
            } => None,
            Place::Menu {
                menu: Menu::Paused | Menu::NotClosed(_),
                ..
            } => self.see_the_game(),
            Place::Menu { .. } => {
                if !matches!(self.status, Status::Opening(_)) {
                    self.place = Place::Home;
                }
                None
            }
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
            Place::Closing => None,
            Place::Menu { menu, focused } => {
                let options = self.options(menu);
                let focused = match button {
                    Up => focused.saturating_sub(1),
                    Down => (focused + 1).min(options.len() - 1),
                    A => return self.choose(menu, &options[focused]),
                    B => return self.leave(menu),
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
            Place::Closing => self.current().map_or(View::Home, View::Closing),
            Place::Menu { menu, focused } => {
                let current = self.current().map(|index| &self.games()[index]);
                let name = current.map(|game| game.name.clone()).unwrap_or_default();
                let (title, body) = match menu {
                    Menu::Power => (Text::WhatToDo, None),
                    Menu::StillOpening => (Text::StillOpening(name), Some(Text::WaitForIt)),
                    Menu::Paused => (Text::IsOpen(name), None),
                    Menu::ConfirmClose => (Text::CloseQuestion(name), Some(Text::MayLoseProgress)),
                    Menu::NotClosed(Stuck::Frozen) => {
                        (Text::NotResponding(name), Some(Text::ForcingDoesNotSave))
                    }
                    Menu::NotClosed(Stuck::StillOpen) => {
                        (Text::StillOpen(name), Some(Text::MayBeAsking))
                    }
                    Menu::NotClosed(Stuck::Denied) => (Text::CannotClose(name), None),
                    Menu::OtherRuns => {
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

    fn no_games(&self) -> bool {
        self.games.as_ref().is_some_and(Vec::is_empty)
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
                if menu != Some(Menu::Power) {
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

    fn open_menu(&mut self, menu: Menu) {
        self.place = Place::Menu { menu, focused: 0 };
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
            Up | Down => {}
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

    fn options(&self, menu: Menu) -> Vec<Text> {
        let current = self.current().map(|index| &self.games()[index]);
        match menu {
            Menu::Power => vec![Text::ExitLauncher, Text::Cancel],
            Menu::StillOpening => vec![Text::SeeItOpening, Text::Cancel],
            Menu::OtherRuns => {
                let name = current.map(|game| game.name.clone()).unwrap_or_default();
                vec![Text::ResumeGame(name), Text::CloseAndOpen, Text::Cancel]
            }
            Menu::TimedOut if current.is_some_and(|game| game.from_steam) => {
                vec![Text::OpenBigPicture, Text::TryAgain, Text::Back]
            }
            Menu::TimedOut => vec![Text::TryAgain, Text::Back],
            Menu::Paused => vec![Text::Resume, Text::CloseGame, Text::SeeOtherGames],
            Menu::ConfirmClose => vec![Text::Cancel, Text::CloseGame],
            Menu::NotClosed(Stuck::Frozen) => vec![Text::KeepWaiting, Text::ForceClose],
            Menu::NotClosed(Stuck::StillOpen) => {
                vec![Text::KeepWaiting, Text::SeeTheGame, Text::ForceClose]
            }
            Menu::NotClosed(Stuck::Denied) => vec![Text::SeeTheGame, Text::Back],
        }
    }

    /// What B does on a menu.
    fn leave(&mut self, menu: Menu) -> Option<FromUi> {
        match menu {
            Menu::ConfirmClose => {
                self.open_menu(Menu::Paused);
                None
            }
            Menu::NotClosed(Stuck::Frozen | Stuck::StillOpen) => self.close(FromUi::KeepWaiting),
            _ => {
                self.place = Place::Home;
                None
            }
        }
    }

    /// Acts on an option of a menu.
    fn choose(&mut self, menu: Menu, option: &Text) -> Option<FromUi> {
        self.place = Place::Home;
        match option {
            Text::CloseGame if menu == Menu::Paused => {
                self.open_menu(Menu::ConfirmClose);
                None
            }
            Text::CloseGame => self.close(FromUi::Close),
            Text::CloseAndOpen => {
                let other = self.game()?.id.clone();
                self.close(FromUi::Switch(other))
            }
            Text::KeepWaiting => self.close(FromUi::KeepWaiting),
            Text::ForceClose => self.close(FromUi::ForceClose),
            Text::Resume | Text::ResumeGame(_) | Text::SeeTheGame => self.see_the_game(),
            Text::ExitLauncher => Some(FromUi::Exit),
            Text::OpenBigPicture => Some(FromUi::BigPicture),
            Text::TryAgain => {
                let id = self.games()[self.current()?].id.clone();
                Some(self.open(id))
            }
            Text::SeeItOpening => {
                self.selected = self.current()?;
                self.place = Place::Opening;
                None
            }
            _ => self.leave(menu),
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
        let options = vec![
            Text::ResumeGame("A".into()),
            Text::CloseAndOpen,
            Text::Cancel,
        ];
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

    fn stuck(id: &str, stuck: Stuck) -> ToUi {
        ToUi::Status(Status::Stuck(id.into(), stuck))
    }

    fn closing(id: &str) -> ToUi {
        ToUi::Status(Status::Closing(id.into()))
    }

    /// The menu of the running game `a`, with `b` next to it.
    fn paused() -> Screens {
        let mut screens = with(&["a", "b"]);
        screens.receive(running("a"));
        screens.receive(ToUi::Paused);
        screens
    }

    /// The menu of a game that did not close, for this reason.
    fn not_closed(why: Stuck) -> Screens {
        let mut screens = paused();
        press(&mut screens, &[Down, A, Down, A]);
        screens.receive(stuck("a", why));
        screens
    }

    #[test]
    fn the_menu_of_a_running_game() {
        let screens = paused();
        let options = vec![Text::Resume, Text::CloseGame, Text::SeeOtherGames];
        assert_eq!(menu(&screens), (Text::IsOpen("A".into()), options, 0));
        let play = Some(FromUi::Play("a".into()));
        assert_eq!(press(&mut screens.clone(), &[A]), play);
        for leave in [&[Down, Down, A][..], &[B]] {
            let mut screens = screens.clone();
            assert_eq!(press(&mut screens, leave), None);
            assert_eq!(screens.view(), View::Home);
        }
        // It comes back over any other screen of the launcher, but only for a running game.
        let mut screens = with(&["a"]);
        press(&mut screens, &[B]);
        screens.receive(ToUi::Paused);
        assert_eq!(menu(&screens).0, Text::WhatToDo);
        screens.receive(running("a"));
        screens.receive(ToUi::Paused);
        screens.receive(running("a"));
        assert_eq!(menu(&screens).0, Text::IsOpen("A".into()));
    }

    #[test]
    fn closing_asks_first() {
        let mut screens = paused();
        assert_eq!(press(&mut screens, &[Down, A]), None);
        let options = vec![Text::Cancel, Text::CloseGame];
        assert_eq!(
            menu(&screens),
            (Text::CloseQuestion("A".into()), options, 0)
        );
        for back in [A, B] {
            let mut screens = screens.clone();
            assert_eq!(press(&mut screens, &[back]), None);
            assert_eq!(menu(&screens).0, Text::IsOpen("A".into()));
        }
        assert_eq!(press(&mut screens, &[Down, A]), Some(FromUi::Close));
        assert_eq!(screens.view(), View::Closing(0));
    }

    #[test]
    fn closing_ignores_buttons() {
        let mut screens = paused();
        press(&mut screens, &[Down, A, Down, A]);
        for button in [Left, Right, Up, Down, A, B] {
            assert_eq!(press(&mut screens, &[button]), None);
            assert_eq!(screens.view(), View::Closing(0));
        }
        assert_eq!(screens.call(), None);
        assert_eq!(screens.view(), View::Closing(0));
    }

    #[test]
    fn a_game_that_does_not_close() {
        let (name, play) = (|| "A".into(), Some(FromUi::Play("a".into())));
        let screens = not_closed(Stuck::Frozen);
        let options = vec![Text::KeepWaiting, Text::ForceClose];
        assert_eq!(menu(&screens), (Text::NotResponding(name()), options, 0));
        for wait in [A, B] {
            let mut screens = screens.clone();
            assert_eq!(press(&mut screens, &[wait]), Some(FromUi::KeepWaiting));
            assert_eq!(screens.view(), View::Closing(0));
        }
        let force = press(&mut screens.clone(), &[Down, A]);
        assert_eq!(force, Some(FromUi::ForceClose));

        let screens = not_closed(Stuck::StillOpen);
        let options = vec![Text::KeepWaiting, Text::SeeTheGame, Text::ForceClose];
        assert_eq!(menu(&screens), (Text::StillOpen(name()), options, 0));
        assert_eq!(press(&mut screens.clone(), &[B]), Some(FromUi::KeepWaiting));
        assert_eq!(press(&mut screens.clone(), &[Down, A]), play);
        let force = press(&mut screens.clone(), &[Down, Down, A]);
        assert_eq!(force, Some(FromUi::ForceClose));

        let mut screens = not_closed(Stuck::Denied);
        let options = vec![Text::SeeTheGame, Text::Back];
        assert_eq!(menu(&screens), (Text::CannotClose(name()), options, 0));
        assert_eq!(press(&mut screens.clone(), &[A]), play);
        assert_eq!(press(&mut screens, &[B]), None);
        // On the main screen, it is a running game like any other.
        assert_eq!(screens.view(), View::Home);
        assert_eq!(
            (screens.note(), screens.hint()),
            (Some(Text::Running), Text::Resume)
        );
        assert_eq!(press(&mut screens, &[A]), play);
    }

    #[test]
    fn a_call_goes_back_to_the_game() {
        let play = Some(FromUi::Play("a".into()));
        assert_eq!(paused().call(), play);
        assert_eq!(not_closed(Stuck::StillOpen).call(), play);
        assert_eq!(not_closed(Stuck::Denied).call(), play);
        let mut frozen = not_closed(Stuck::Frozen);
        assert_eq!(frozen.call(), None);
        assert_eq!(menu(&frozen).0, Text::NotResponding("A".into()));
    }

    #[test]
    fn a_call_leaves_the_other_menus() {
        let mut power = with(&["a", "b"]);
        assert_eq!(power.call(), None);
        assert_eq!(power.view(), View::Home);
        press(&mut power, &[B]);
        assert_eq!(power.call(), None);
        assert_eq!(power.view(), View::Home);
        let mut confirm = paused();
        press(&mut confirm, &[Down, A]);
        assert_eq!(confirm.call(), None);
        assert_eq!(confirm.view(), View::Home);
        // Nothing while a game opens.
        let mut opens = with(&["a", "b"]);
        press(&mut opens, &[A]);
        assert_eq!(opens.call(), None);
        assert_eq!(opens.view(), View::Opening(0));
    }

    #[test]
    fn the_end_leaves_every_menu() {
        let mut confirm = paused();
        press(&mut confirm, &[Down, A]);
        let mut switch = paused();
        press(&mut switch, &[B, Right, A]);
        let mut closes = paused();
        press(&mut closes, &[Down, A, Down, A]);
        let menus = [
            paused(),
            confirm,
            switch,
            closes,
            not_closed(Stuck::Frozen),
            not_closed(Stuck::StillOpen),
            not_closed(Stuck::Denied),
        ];
        for mut screens in menus {
            screens.receive(ToUi::Ended("a".into()));
            assert_eq!((screens.view(), screens.selected()), (View::Home, 0));
            // A opens it again, and nothing is said about the one that ended.
            assert_eq!(press(&mut screens, &[A]), Some(FromUi::Play("a".into())));
            assert_eq!(screens.view(), View::Opening(0));
        }
    }

    #[test]
    fn the_other_game_opens_after_the_first() {
        let mut screens = with(&["a", "b"]);
        screens.receive(running("a"));
        press(&mut screens, &[Right, A]);
        assert_eq!(
            press(&mut screens, &[Down, A]),
            Some(FromUi::Switch("b".into()))
        );
        assert_eq!((screens.view(), screens.selected()), (View::Closing(0), 0));
        screens.receive(closing("a"));
        assert_eq!(screens.view(), View::Closing(0));
        let mut after_force = screens.clone();
        after_force.receive(stuck("a", Stuck::Frozen));
        for mut screens in [screens, after_force] {
            screens.receive(opening("b"));
            assert_eq!((screens.view(), screens.selected()), (View::Opening(1), 1));
        }
    }
}
