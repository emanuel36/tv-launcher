//! The settings and the list of displays.

use tv_core::battery::{Battery, Pad};
use tv_core::game::Button::{self, A, B, Down, L, Left, Menu, R, Right, Up};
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
    /// Whether a row has a use now. A warning needs a controller that tells its battery.
    fn has_row(&self, row: Row) -> bool {
        let is_known = |pad: &Pad| pad.battery != Battery::Unknown;
        row != Row::BatteryWarning || self.pads.iter().any(is_known)
    }

    /// The controllers changed, and the row with the focus may have left with them.
    pub(super) fn leave_lost_row(&mut self) {
        if let Place::Settings { row, on_tabs } = self.place
            && !self.has_row(Row::ALL[row])
        {
            let category = Row::ALL[row].category();
            let first = Row::ALL.iter().position(|row| row.category() == category);
            self.place = Place::Settings {
                row: first.unwrap_or(0),
                on_tabs,
            };
        }
    }

    pub(super) fn open_settings(&mut self, row: Row) {
        let row = Row::ALL.iter().position(|it| *it == row).unwrap_or(0);
        self.place = Place::Settings {
            row,
            on_tabs: false,
        };
    }

    /// Goes to the first row of the category before or after this one, or stays on the tabs.
    fn change_tab(&mut self, category: Label, button: Button, on_tabs: bool) {
        let tabs = Row::CATEGORIES;
        let step = match button {
            L | Left => tabs.len() - 1,
            _ => 1,
        };
        let at = tabs.iter().position(|it| *it == category).unwrap_or(0);
        let next = tabs[(at + step) % tabs.len()];
        let row = Row::ALL.iter().position(|row| row.category() == next);
        self.place = Place::Settings {
            row: row.unwrap_or(0),
            on_tabs,
        };
    }

    /// `row` is the first of its category while the focus is on the tabs.
    pub(super) fn press_tabs(&mut self, row: usize, button: Button) {
        match button {
            L | R | Left | Right => self.change_tab(Row::ALL[row].category(), button, true),
            Down | A => self.open_settings(Row::ALL[row]),
            B | Menu => self.place = Place::Home,
            _ => {}
        }
    }

    pub(super) fn press_settings(&mut self, row: usize, button: Button) -> Option<FromUi> {
        let current = Row::ALL[row];
        let count = current.values().len();
        // Those of a category are together.
        let is_of_it = |row: &&Row| row.category() == current.category();
        match button {
            L | R => self.change_tab(current.category(), button, false),
            Up => match row.checked_sub(1).map(|row| &Row::ALL[row]) {
                Some(before) if is_of_it(&before) => self.open_settings(*before),
                _ => self.place = Place::Settings { row, on_tabs: true },
            },
            Down => {
                if let Some(next) = Row::ALL.get(row + 1).filter(is_of_it)
                    && self.has_row(*next)
                {
                    self.open_settings(*next);
                }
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

    pub(super) fn view_settings(&self, row: usize, on_tabs: bool) -> View {
        let category = Row::ALL[row].category();
        let rows = Row::ALL.iter().enumerate();
        let is_shown = |row: Row| row.category() == category && self.has_row(row);
        let rows: Vec<_> = rows.filter(|(_, row)| is_shown(**row)).collect();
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
            on_tabs,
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
            L | R => self.change_tab(Label::Display, button, false),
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
            on_tabs: false,
            title: Some(Label::StartsByItself),
            lines: line.collect(),
            focused,
        }
    }
}
