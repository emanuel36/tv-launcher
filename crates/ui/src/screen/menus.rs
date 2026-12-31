//! The menus: a question and its options.

use tv_core::game::Button::{self, A, B, Down, Up};
use tv_core::game::{FromUi, Power, Status, Stuck};
use tv_core::rows::Row;
use tv_core::texts::Text;

use super::choose::Grid;
use super::{Place, Screens, View};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Menu {
    Power,
    /// The same, with a game that may lose something.
    ConfirmPower(Power),
    /// What can be done with the selected game.
    Options,
    /// There is no game to show.
    Empty,
    StillOpening,
    TimedOut,
    /// The user came back from the running game.
    Paused,
    ConfirmClose,
    /// Another game was asked for while one runs.
    OtherRuns,
    /// The game did not close, for this reason.
    NotClosed(Stuck),
    /// Another picture is on the display, and goes back without an answer.
    Picture,
}

impl Screens {
    pub(super) fn open_menu(&mut self, menu: Menu) {
        self.place = Place::Menu { menu, focused: 0 };
    }

    pub(super) fn press_menu(
        &mut self,
        menu: Menu,
        focused: usize,
        button: Button,
    ) -> Option<FromUi> {
        let options = self.options(menu);
        let focused = match button {
            Up => focused.saturating_sub(1),
            Down => (focused + 1).min(options.len() - 1),
            A => return self.choose(menu, &options[focused]),
            B => return self.leave(menu),
            _ => focused,
        };
        self.place = Place::Menu { menu, focused };
        None
    }

    pub(super) fn view_menu(&self, menu: Menu, focused: usize) -> View {
        let current = self.current().map(|index| &self.games()[index]);
        let name = current.map(|game| game.name.clone()).unwrap_or_default();
        let selected = || {
            self.game()
                .map(|game| game.name.clone())
                .unwrap_or_default()
        };
        let (title, body) = match menu {
            Menu::Power => (Text::WhatToDo, None),
            Menu::ConfirmPower(power) => {
                let question = match power {
                    Power::Sleep => Text::SleepQuestion,
                    Power::ShutDown => Text::ShutDownQuestion,
                };
                (question, Some(Text::OpenMayLoseProgress(name)))
            }
            Menu::Options => (Text::Name(selected()), Some(Text::HowToShowAgain)),
            Menu::Empty => (Text::NoGames, Some(Text::ChooseFromPc)),
            Menu::StillOpening => (Text::StillOpening(name), Some(Text::WaitForIt)),
            Menu::Paused => (Text::IsOpen(name), None),
            Menu::ConfirmClose => (Text::CloseQuestion(name), Some(Text::MayLoseProgress)),
            Menu::NotClosed(Stuck::Frozen) => {
                (Text::NotResponding(name), Some(Text::ForcingDoesNotSave))
            }
            Menu::NotClosed(Stuck::StillOpen) => (Text::StillOpen(name), Some(Text::MayBeAsking)),
            Menu::NotClosed(Stuck::Denied) => (Text::CannotClose(name), None),
            Menu::Picture => (Text::KeepPicture, Some(Text::GoesBackIn(self.seconds))),
            Menu::OtherRuns => (Text::StillOpen(name), Some(Text::CloseBefore(selected()))),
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

    fn options(&self, menu: Menu) -> Vec<Text> {
        let current = self.current().map(|index| &self.games()[index]);
        match menu {
            Menu::Power => vec![Text::Sleep, Text::ShutDown, Text::ExitLauncher],
            Menu::ConfirmPower(Power::Sleep) => vec![Text::Cancel, Text::Sleep],
            Menu::ConfirmPower(Power::ShutDown) => vec![Text::Cancel, Text::ShutDown],
            Menu::Options => vec![Text::HideGame, Text::Cancel],
            Menu::Empty => vec![Text::ChooseGames, Text::OpenSettings],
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
            // The first one is safe, as a second press may come before the picture.
            Menu::Picture => vec![Text::Undo, Text::Keep],
        }
    }

    /// What B does on a menu.
    fn leave(&mut self, menu: Menu) -> Option<FromUi> {
        match menu {
            Menu::ConfirmClose => {
                self.open_menu(Menu::Paused);
                None
            }
            // The second takes the place of the main screen, where B does the same.
            Menu::ConfirmPower(_) | Menu::Empty => {
                self.open_menu(Menu::Power);
                None
            }
            Menu::NotClosed(Stuck::Frozen | Stuck::StillOpen) => self.close(FromUi::KeepWaiting),
            Menu::Picture => {
                self.leave_picture();
                Some(FromUi::KeepPicture(false))
            }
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
            Text::Sleep => self.ask_power(menu, Power::Sleep),
            Text::ShutDown => self.ask_power(menu, Power::ShutDown),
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
            Text::HideGame => self.hide_selected(),
            Text::Keep => {
                self.keep_picture();
                Some(FromUi::KeepPicture(true))
            }
            Text::ChooseGames => {
                self.place = Place::Choose(Grid::default());
                None
            }
            Text::OpenSettings => {
                self.open_settings(Row::ALL[0]);
                None
            }
            _ => self.leave(menu),
        }
    }

    /// Asks first if a game may lose something.
    fn ask_power(&mut self, menu: Menu, power: Power) -> Option<FromUi> {
        let is_free = matches!(self.status, Status::Idle | Status::TimedOut(_));
        if is_free || menu != Menu::Power {
            return Some(FromUi::Power(power));
        }
        self.open_menu(Menu::ConfirmPower(power));
        None
    }

    /// Takes the selected game out of the row. The one of the moment only leaves when it ends.
    fn hide_selected(&mut self) -> Option<FromUi> {
        let id = self.game()?.id.clone();
        if let Some(found) = self.found.iter_mut().flatten().find(|it| it.card.id == id) {
            found.is_shown = false;
        }
        if self.current() != Some(self.selected) || self.status == Status::Idle {
            self.games
                .iter_mut()
                .for_each(|games| games.retain(|game| game.id != id));
            self.selected = 0;
        }
        Some(FromUi::Show(id, false))
    }
}
