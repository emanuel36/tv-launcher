//! What the user changes on the screens of the launcher. It is saved and works at once.

use std::path::PathBuf;

use tv_core::game::ToUi;
use tv_core::rows::Row;
use tv_core::settings::Settings;

use super::games::{Program, Work};
use super::{Launcher, log_name};
use crate::tv::Order;

impl Launcher {
    /// Changes the settings. If they cannot be saved now, they are later.
    pub(super) fn change(&mut self, change: impl Fn(&mut Settings) + 'static) {
        if let Err(error) = self.tv.change(change) {
            let code = error.raw_os_error();
            self.log(format!("the settings were not saved: {code:?}"));
        }
    }

    pub(super) fn set(&mut self, row: Row, value: usize) {
        self.log(format!("{row:?} is {value}"));
        if row == Row::Startup {
            if let Err(error) = self.startup.set(value == 0) {
                self.log(format!("it did not change: {:?}", error.raw_os_error()));
                self.send_settings();
            }
            return;
        }
        self.change(move |settings| row.set(settings, value));
        match row {
            Row::Steam | Row::SortBy => {
                self.send_games();
            }
            // What was turned on is applied now. The rest stays as it is until the next session.
            Row::BestMode | Row::Hdr if value == 0 && self.current.is_none() => {
                if let Some(id) = self.tv.session.display().map(str::to_owned) {
                    let _ = self.tv.orders.send(Order::Apply {
                        id,
                        only_sound: false,
                    });
                }
            }
            _ => {}
        }
    }

    pub(super) fn set_auto(&mut self, id: &str, is_on: bool) {
        self.log(format!("a display opens by itself: {is_on}"));
        let id = id.to_owned();
        self.change(move |settings| {
            let known = settings.displays.iter_mut().find(|it| it.id == id);
            known.into_iter().for_each(|it| it.auto = is_on);
        });
    }

    pub(super) fn show_game(&mut self, id: &str, is_shown: bool) {
        self.log(format!("{} is shown: {is_shown}", log_name(id)));
        let game = id.to_owned();
        self.change(move |settings| _ = settings.chosen.insert(game.clone(), is_shown));
        self.send_games();
        if is_shown {
            self.ask_for_art();
        }
    }

    pub(super) fn browse(&mut self, path: Option<PathBuf>) {
        let _ = self.finder.send(Work::Browse(path));
    }

    /// Finds out what a program is, and adds it if the user chose it.
    pub(super) fn look_into(&mut self, path: PathBuf, is_added: bool) {
        let all = self.all.clone();
        let _ = self.programs.send(Program {
            path,
            is_added,
            all,
        });
    }

    pub(super) fn send_settings(&mut self) {
        let mut settings = self.tv.settings.clone();
        // The user may have changed it in Windows.
        settings.startup = self.startup.is_on();
        self.send(&ToUi::Settings(Box::new(settings)));
        let ids = self.tv.connected();
        self.send(&ToUi::Connected(ids));
    }
}
