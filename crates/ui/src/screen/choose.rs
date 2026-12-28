//! The grid with everything that was found, to choose what the launcher shows.

use tv_core::game::Button::{self, A, B, Down, L, Left, R, Right, Up, X, Y};
use tv_core::game::{Found, FromUi};
use tv_core::rows::Row;

use super::{Place, Screens, View};

pub const COLUMNS: usize = 7;
const TABS: usize = 3;

/// Where the user is on the grid.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Grid {
    /// All, Steam or programs.
    pub tab: usize,
    pub focused: usize,
    /// It opened by itself, on the first use.
    pub is_first: bool,
}

/// What the last search brought.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tally {
    Shown(usize),
    New(usize),
}

impl Screens {
    pub fn found(&self) -> &[Found] {
        self.found.as_deref().unwrap_or_default()
    }

    pub(super) fn shown_count(&self) -> usize {
        self.found().iter().filter(|found| found.is_shown).count()
    }

    /// Indexes of what is in a tab, with the new ones first.
    fn listed(&self, tab: usize) -> Vec<usize> {
        let is_in_tab = |found: &Found| match tab {
            1 => found.card.from_steam,
            2 => !found.card.from_steam,
            _ => true,
        };
        let all = self.found().iter().enumerate();
        let mut listed: Vec<(usize, bool)> = all
            .filter(|(_, found)| is_in_tab(found))
            .map(|(index, found)| (index, !found.is_new))
            .collect();
        listed.sort_by_key(|(_, is_old)| *is_old);
        listed.into_iter().map(|(index, _)| index).collect()
    }

    /// Takes the list again, without moving the focus to something else.
    pub(super) fn take_found(&mut self, found: Vec<Found>) {
        let focused = match self.place {
            Place::Choose(grid) => {
                let index = self.listed(grid.tab).get(grid.focused).copied();
                index.map(|index| self.found()[index].card.id.clone())
            }
            _ => None,
        };
        self.found = Some(found);
        if let Place::Choose(mut grid) = self.place {
            let listed = self.listed(grid.tab);
            let same = listed
                .iter()
                .position(|index| Some(&self.found()[*index].card.id) == focused.as_ref());
            let last = listed.len().saturating_sub(1);
            grid.focused = same.unwrap_or(grid.focused.min(last));
            self.place = Place::Choose(grid);
        }
    }

    pub(super) fn press_choose(&mut self, mut grid: Grid, button: Button) -> Option<FromUi> {
        let listed = self.listed(grid.tab);
        self.tally = None;
        match button {
            X => {
                self.from_first = grid.is_first;
                return Some(self.browse(None, None));
            }
            Y => {
                self.from_first = grid.is_first;
                self.place = Place::Searching;
                return Some(FromUi::Search);
            }
            A => {
                let found = self.found.as_mut()?.get_mut(*listed.get(grid.focused)?)?;
                found.is_shown = !found.is_shown;
                return Some(FromUi::Show(found.card.id.clone(), found.is_shown));
            }
            B if grid.is_first => return self.finish_first_use(),
            B => {
                return {
                    self.open_settings(Row::ChooseGames);
                    None
                };
            }
            L => (grid.tab, grid.focused) = ((grid.tab + TABS - 1) % TABS, 0),
            R => (grid.tab, grid.focused) = ((grid.tab + 1) % TABS, 0),
            Left => grid.focused = grid.focused.saturating_sub(1),
            Right if grid.focused + 1 < listed.len() => grid.focused += 1,
            Up if grid.focused >= COLUMNS => grid.focused -= COLUMNS,
            Down if !listed.is_empty() => {
                let last = listed.len() - 1;
                if grid.focused / COLUMNS < last / COLUMNS {
                    grid.focused = (grid.focused + COLUMNS).min(last);
                }
            }
            _ => {}
        }
        self.place = Place::Choose(grid);
        None
    }

    pub(super) fn finish_first_use(&mut self) -> Option<FromUi> {
        self.place = Place::Home;
        self.from_first = false;
        self.settings.is_set_up = true;
        Some(FromUi::SetUp)
    }

    /// Goes to the grid, on this game if there is one.
    pub(super) fn show_grid(&mut self, id: Option<&str>) {
        let place = self
            .listed(0)
            .iter()
            .position(|index| Some(self.found()[*index].card.id.as_str()) == id);
        self.place = Place::Choose(Grid {
            tab: 0,
            focused: place.unwrap_or(0),
            is_first: self.from_first,
        });
    }

    pub(super) fn view_choose(&self, grid: Grid) -> View {
        View::Choose {
            tab: grid.tab,
            listed: self.listed(grid.tab),
            focused: grid.focused,
            tally: self.tally.unwrap_or(Tally::Shown(self.shown_count())),
        }
    }
}
