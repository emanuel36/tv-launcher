//! The settings, the list of displays and the page of each one.

use tv_core::battery::{Battery, Pad};
use tv_core::displays::{Abilities, Mode, Picture};
use tv_core::game::Button::{self, A, B, Down, L, Left, Menu, R, Right, Up};
use tv_core::game::{FromUi, Status};
use tv_core::labels::Label;
use tv_core::rows::Row;
use tv_core::settings::Known;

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
    /// A display, which opens its page.
    Display {
        opens_here: bool,
    },
    /// What the automatic choice gives now.
    AutomaticSize(u32, u32),
    AutomaticRate(u32),
    /// It turns HDR on.
    AutomaticHdr,
    Size(u32, u32),
    Rate(u32),
    /// There is nothing to choose.
    Fixed(Label),
}

/// What is above the rows of the screens that the settings open.
#[derive(Clone, Debug, PartialEq)]
pub enum Title {
    Displays,
    /// A display, and how it is now.
    Display {
        name: String,
        /// Zeros if it is not known.
        now: Mode,
        has_hdr_on: bool,
    },
}

/// A row of the page of a display.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    Size,
    Rate,
    Hdr,
    Auto,
}

/// The value before or after this one, where automatic comes first and the ends meet.
fn step<T: Copy + PartialEq>(values: &[T], value: Option<T>, forward: bool) -> Option<T> {
    let at = value.and_then(|value| values.iter().position(|it| *it == value));
    let count = values.len() + 1;
    let at = at.map_or(0, |at| at + 1);
    let next = (at + if forward { 1 } else { count - 1 }) % count;
    next.checked_sub(1).map(|next| values[next])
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
            note: None,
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
            Right | A => {
                let display = self.settings.displays.get(focused)?;
                self.draft = display.picture;
                self.place = Place::Display {
                    at: focused,
                    focused: 0,
                };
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
            note: self.abilities(display).map(|_| Label::ConnectedNow),
            value: Value::Display {
                opens_here: display.auto,
            },
        });
        View::Settings {
            category: Label::Display,
            on_tabs: false,
            title: Some(Title::Displays),
            note: Some(Label::NewDisplays),
            lines: line.collect(),
            focused,
        }
    }

    /// What a display can show, if it is connected.
    fn abilities(&self, display: &Known) -> Option<&Abilities> {
        self.connected.iter().find(|it| it.id == display.id)
    }

    /// The rows of the page of a display. Its picture can only be chosen while its modes are known.
    fn parts(&self, display: &Known) -> &'static [Part] {
        match self.abilities(display) {
            Some(can) if !can.modes.is_empty() => &[Part::Size, Part::Rate, Part::Hdr, Part::Auto],
            _ => &[Part::Auto],
        }
    }

    pub(super) fn press_display(
        &mut self,
        at: usize,
        focused: usize,
        button: Button,
    ) -> Option<FromUi> {
        let display = self.settings.displays.get(at)?;
        let parts = self.parts(display);
        let last = parts.len() - 1;
        let focused = focused.min(last);
        let go = |focused| Place::Display { at, focused };
        match button {
            Up => self.place = go(focused.saturating_sub(1)),
            Down => self.place = go((focused + 1).min(last)),
            L | R => self.change_tab(Label::Display, button, false),
            B => self.place = Place::Displays { focused: at },
            Menu => self.place = Place::Home,
            Left | Right | A if parts[focused] == Part::Auto => {
                let display = &mut self.settings.displays[at];
                display.auto = !display.auto;
                return Some(FromUi::Auto(display.id.clone(), display.auto));
            }
            // It would change under the game.
            Left | Right | A if self.status != Status::Idle => {}
            A if self.draft != display.picture => {
                self.applied = (at, focused);
                return Some(FromUi::Picture(display.id.clone(), self.draft));
            }
            Left | Right => {
                let can = self.abilities(display)?;
                self.draft = change(self.draft, can, display.auto, parts[focused], button);
            }
            _ => {}
        }
        None
    }

    pub(super) fn view_display(&self, at: usize, focused: usize) -> View {
        let Some(display) = self.settings.displays.get(at) else {
            return View::Home;
        };
        let can = self.abilities(display);
        let parts = self.parts(display);
        let is_known = parts.len() > 1;
        let unknown = Abilities::default();
        let note = match can {
            _ if self.is_refused => Label::PictureRefused,
            None => Label::ConnectToChoose,
            Some(_) if !is_known => Label::StreamedPicture,
            Some(_) if self.status != Status::Idle => Label::CloseGameToChoose,
            Some(_) if self.draft != display.picture => Label::PressToApply,
            Some(_) => Label::OnlyWhileOpen,
        };
        let line = |part: &Part| {
            let label = match part {
                Part::Size => Label::Resolution,
                Part::Rate => Label::RefreshRate,
                Part::Hdr => Label::Hdr,
                Part::Auto => Label::StartsByItself,
            };
            Line {
                name: String::new(),
                label: Some(label),
                note: None,
                value: value_of(*part, &self.draft, can.unwrap_or(&unknown), display.auto),
            }
        };
        View::Settings {
            category: Label::Display,
            on_tabs: false,
            title: Some(Title::Display {
                name: display.name.clone(),
                now: can.map(|can| can.now).unwrap_or_default(),
                has_hdr_on: can.is_some_and(|can| can.hdr == Some(true)),
            }),
            note: Some(note),
            lines: parts.iter().map(line).collect(),
            focused: focused.min(parts.len() - 1),
        }
    }

    /// Asks about the new picture, or tells how much time is left. Without any, it went back.
    pub(super) fn ask_picture(&mut self, seconds: u32) {
        self.seconds = seconds;
        let is_asking = matches!(
            self.place,
            Place::Menu {
                menu: super::menus::Menu::Picture,
                ..
            }
        );
        match seconds {
            0 if is_asking => self.leave_picture(),
            0 => self.forget_draft(),
            _ if is_asking => {}
            _ => self.open_menu(super::menus::Menu::Picture),
        }
    }

    /// Back to the page of the display, as it is saved.
    pub(super) fn leave_picture(&mut self) {
        let (at, focused) = self.applied;
        self.place = Place::Display { at, focused };
        self.forget_draft();
    }

    /// The picture that was asked for is not there.
    pub(super) fn forget_draft(&mut self) {
        let display = self.settings.displays.get(self.applied.0);
        self.draft = display.map(|display| display.picture).unwrap_or_default();
    }

    /// The new picture is good, and the agent saves it.
    pub(super) fn keep_picture(&mut self) {
        let draft = self.draft;
        let display = self.settings.displays.get_mut(self.applied.0);
        display.into_iter().for_each(|it| it.picture = draft);
        self.leave_picture();
    }
}

/// Goes to the value before or after the one of a row.
fn change(draft: Picture, can: &Abilities, is_auto: bool, part: Part, button: Button) -> Picture {
    let forward = button == Right;
    let mut new = draft;
    match part {
        Part::Size => new.size = step(&can.sizes(), draft.size, forward),
        Part::Rate => new.hz = step(&rates(&draft, can, is_auto), draft.hz, forward),
        Part::Hdr if can.hdr.is_some() => new.hdr = step(&[true, false], draft.hdr, forward),
        Part::Hdr | Part::Auto => {}
    }
    // Another resolution may not have it.
    new.hz = new.hz.filter(|hz| rates(&new, can, is_auto).contains(hz));
    new
}

/// The refresh rates at the resolution that a picture has.
fn rates(picture: &Picture, can: &Abilities, is_auto: bool) -> Vec<u32> {
    let mode = can.mode_for(picture, is_auto);
    can.rates((mode.width, mode.height))
}

fn value_of(part: Part, picture: &Picture, can: &Abilities, is_auto: bool) -> Value {
    let mode = can.mode_for(picture, is_auto);
    match part {
        Part::Size => match picture.size {
            Some(_) => Value::Size(mode.width, mode.height),
            None => Value::AutomaticSize(mode.width, mode.height),
        },
        Part::Rate => match picture.hz {
            Some(_) => Value::Rate(mode.hz),
            None => Value::AutomaticRate(mode.hz),
        },
        Part::Hdr => match picture.hdr {
            _ if can.hdr.is_none() => Value::Fixed(Label::NoHdr),
            Some(true) => Value::Label(Label::On),
            Some(false) => Value::Label(Label::Off),
            None if is_auto => Value::AutomaticHdr,
            None => Value::Label(Label::Automatic),
        },
        Part::Auto => Value::Label(if is_auto { Label::On } else { Label::Off }),
    }
}
