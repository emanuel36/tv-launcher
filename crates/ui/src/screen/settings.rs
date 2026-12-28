//! The settings and the list of displays.

use tv_core::game::Button::{self, A, B, Down, Left, Menu, Right, Up};
use tv_core::game::FromUi;
use tv_core::labels::Label;
use tv_core::rows::Row;

use super::choose::Grid;
use super::{Place, Screens, View};

/// A row of the settings on the screen.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub name: String,
    pub label: Option<Label>,
    /// A small text next to the name.
    pub note: Option<Label>,
    pub value: Value,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Value {
    Label(Label),
    /// How many things there are on the screen that it opens.
    Opens(usize),
}

impl Screens {
    pub(super) fn open_settings(&mut self, row: Row) {
        let row = Row::ALL.iter().position(|it| *it == row).unwrap_or(0);
        self.place = Place::Settings { row };
    }

    pub(super) fn press_settings(&mut self, row: usize, button: Button) -> Option<FromUi> {
        let current = Row::ALL[row];
        let count = current.values().len();
        match button {
            Up => {
                self.place = Place::Settings {
                    row: row.saturating_sub(1),
                }
            }
            Down => {
                let row = (row + 1).min(Row::ALL.len() - 1);
                self.place = Place::Settings { row };
            }
            B | Menu => self.place = Place::Home,
            Right | A if count == 0 => match current {
                Row::ChooseGames => self.place = Place::Choose(Grid::default()),
                _ => self.place = Place::Displays { focused: 0 },
            },
            Left | Right | A if count > 0 => {
                let step = if button == Left { count - 1 } else { 1 };
                let value = (current.value(&self.settings) + step) % count;
                // Shown at once, without waiting for the agent.
                current.set(&mut self.settings, value);
                return Some(FromUi::Set(current, value));
            }
            _ => {}
        }
        None
    }

    pub(super) fn view_settings(&self, row: usize) -> View {
        let category = Row::ALL[row].category();
        let rows = Row::ALL.iter().enumerate();
        let rows: Vec<_> = rows.filter(|(_, it)| it.category() == category).collect();
        let line = |row: Row| Line {
            name: String::new(),
            label: Some(row.label()),
            note: None,
            value: match row {
                Row::KnownDisplays => Value::Opens(self.settings.displays.len()),
                Row::ChooseGames => Value::Opens(self.shown_count()),
                _ => Value::Label(row.values()[row.value(&self.settings)]),
            },
        };
        View::Settings {
            category,
            title: None,
            lines: rows.iter().map(|(_, row)| line(**row)).collect(),
            focused: rows.iter().position(|(at, _)| *at == row).unwrap_or(0),
        }
    }

    pub(super) fn press_displays(&mut self, focused: usize, button: Button) -> Option<FromUi> {
        let last = self.settings.displays.len().saturating_sub(1);
        match button {
            Up => {
                self.place = Place::Displays {
                    focused: focused.saturating_sub(1),
                }
            }
            Down => {
                self.place = Place::Displays {
                    focused: (focused + 1).min(last),
                }
            }
            B => self.open_settings(Row::KnownDisplays),
            Menu => self.place = Place::Home,
            Left | Right | A => {
                let display = self.settings.displays.get_mut(focused)?;
                display.auto = !display.auto;
                return Some(FromUi::Auto(display.id.clone(), display.auto));
            }
            _ => {}
        }
        None
    }

    pub(super) fn view_displays(&self, focused: usize) -> View {
        let displays = self.settings.displays.iter();
        let line = displays.map(|display| Line {
            name: display.name.clone(),
            label: None,
            note: self
                .connected
                .contains(&display.id)
                .then_some(Label::ConnectedNow),
            value: Value::Label(if display.auto { Label::On } else { Label::Off }),
        });
        View::Settings {
            category: Label::Display,
            title: Some(Label::StartsByItself),
            lines: line.collect(),
            focused,
        }
    }
}
