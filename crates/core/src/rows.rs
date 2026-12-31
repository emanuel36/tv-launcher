//! The rows of the settings, and how each one changes them.

use serde::{Deserialize, Serialize};

use crate::labels::Label;
use crate::settings::{Icons, Settings, Sort, Warning};
use crate::texts::Language;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Row {
    KnownDisplays,
    Delay,
    BestMode,
    Hdr,
    Steam,
    ChooseGames,
    SortBy,
    ButtonIcons,
    BatteryWarning,
    Language,
    Animations,
    TextSize,
    Sounds,
    Audio,
    Startup,
    Mouse,
}

const DELAYS: [u32; 3] = [0, 5, 10];
const SORTS: [Sort; 3] = [Sort::LastPlayed, Sort::ByName, Sort::MostPlayed];
const ICONS: [Icons; 3] = [Icons::Automatic, Icons::Xbox, Icons::PlayStation];
const WARNINGS: [Warning; 3] = [Warning::At20, Warning::At10, Warning::Never];
const LANGUAGES: [Option<Language>; 4] = [
    None,
    Some(Language::English),
    Some(Language::Portuguese),
    Some(Language::Spanish),
];

impl Row {
    /// In the order of the screen. Those of a category are together.
    pub const ALL: [Self; 16] = [
        Self::KnownDisplays,
        Self::Delay,
        Self::BestMode,
        Self::Hdr,
        Self::Steam,
        Self::ChooseGames,
        Self::SortBy,
        Self::ButtonIcons,
        Self::BatteryWarning,
        Self::Language,
        Self::Animations,
        Self::TextSize,
        Self::Sounds,
        Self::Audio,
        Self::Startup,
        Self::Mouse,
    ];

    pub const CATEGORIES: [Label; 5] = [
        Label::Display,
        Label::Games,
        Label::Controller,
        Label::Appearance,
        Label::System,
    ];

    pub fn category(self) -> Label {
        match self {
            Self::KnownDisplays | Self::Delay | Self::BestMode | Self::Hdr => Label::Display,
            Self::Steam | Self::ChooseGames | Self::SortBy => Label::Games,
            Self::ButtonIcons | Self::BatteryWarning => Label::Controller,
            Self::Language | Self::Animations | Self::TextSize | Self::Sounds => Label::Appearance,
            Self::Audio | Self::Startup | Self::Mouse => Label::System,
        }
    }

    pub fn label(self) -> Label {
        match self {
            Self::KnownDisplays => Label::KnownDisplays,
            Self::Delay => Label::Delay,
            Self::BestMode => Label::BestMode,
            Self::Hdr => Label::Hdr,
            Self::Steam => Label::Steam,
            Self::ChooseGames => Label::ChooseGames,
            Self::SortBy => Label::SortBy,
            Self::ButtonIcons => Label::ButtonIcons,
            Self::BatteryWarning => Label::BatteryWarning,
            Self::Language => Label::Language,
            Self::Animations => Label::Animations,
            Self::TextSize => Label::TextSize,
            Self::Sounds => Label::Sounds,
            Self::Audio => Label::Audio,
            Self::Startup => Label::Startup,
            Self::Mouse => Label::Mouse,
        }
    }

    /// What it can be set to. Empty for those that open another screen.
    pub fn values(self) -> &'static [Label] {
        match self {
            Self::KnownDisplays | Self::ChooseGames => &[],
            Self::Delay => &[Label::None, Label::FiveSeconds, Label::TenSeconds],
            Self::BestMode | Self::Hdr | Self::Steam | Self::Startup | Self::Mouse => {
                &[Label::On, Label::Off]
            }
            Self::SortBy => &[Label::LastPlayed, Label::ByName, Label::MostPlayed],
            Self::ButtonIcons => &[Label::Automatic, Label::Xbox, Label::PlayStation],
            Self::BatteryWarning => &[Label::At20, Label::At10, Label::Never],
            Self::Language => &[
                Label::AsWindows,
                Label::English,
                Label::Portuguese,
                Label::Spanish,
            ],
            Self::Animations => &[Label::Full, Label::Reduced],
            Self::TextSize => &[Label::Normal, Label::Large],
            Self::Sounds => &[Label::Off, Label::On],
            Self::Audio => &[Label::ToTheTv, Label::AsItIs],
        }
    }

    /// Index of its value now.
    pub fn value(self, settings: &Settings) -> usize {
        match self {
            Self::KnownDisplays | Self::ChooseGames => 0,
            Self::Delay => index(&DELAYS, settings.delay_seconds),
            Self::BestMode => usize::from(!settings.best_mode),
            Self::Hdr => usize::from(!settings.hdr),
            Self::Steam => usize::from(!settings.steam),
            Self::SortBy => index(&SORTS, settings.sort),
            Self::ButtonIcons => index(&ICONS, settings.icons),
            Self::BatteryWarning => index(&WARNINGS, settings.battery_warning),
            Self::Language => index(&LANGUAGES, settings.language),
            Self::Animations => usize::from(settings.reduced),
            Self::TextSize => usize::from(settings.large_text),
            Self::Sounds => usize::from(settings.sounds),
            Self::Audio => usize::from(!settings.sound),
            Self::Startup => usize::from(!settings.startup),
            Self::Mouse => usize::from(!settings.mouse),
        }
    }

    /// Changes it. An index that it does not have changes nothing.
    pub fn set(self, settings: &mut Settings, value: usize) {
        if value >= self.values().len() {
            return;
        }
        let is_first = value == 0;
        match self {
            Self::KnownDisplays | Self::ChooseGames => {}
            Self::Delay => settings.delay_seconds = DELAYS[value],
            Self::BestMode => settings.best_mode = is_first,
            Self::Hdr => settings.hdr = is_first,
            Self::Steam => settings.steam = is_first,
            Self::SortBy => settings.sort = SORTS[value],
            Self::ButtonIcons => settings.icons = ICONS[value],
            Self::BatteryWarning => settings.battery_warning = WARNINGS[value],
            Self::Language => settings.language = LANGUAGES[value],
            Self::Animations => settings.reduced = !is_first,
            Self::TextSize => settings.large_text = !is_first,
            Self::Sounds => settings.sounds = !is_first,
            Self::Audio => settings.sound = is_first,
            Self::Startup => settings.startup = is_first,
            Self::Mouse => settings.mouse = is_first,
        }
    }
}

fn index<T: PartialEq>(values: &[T], value: T) -> usize {
    values.iter().position(|it| *it == value).unwrap_or(0)
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_row_goes_through_its_values() {
        for row in Row::ALL {
            let mut settings = Settings::default();
            let default = usize::from(matches!(row, Row::Delay | Row::Startup));
            assert_eq!(row.value(&settings), default, "{row:?}");
            for value in 0..row.values().len() {
                row.set(&mut settings, value);
                assert_eq!(row.value(&settings), value, "{row:?}");
            }
            let before = settings.clone();
            row.set(&mut settings, 9);
            assert_eq!(settings, before);
        }
    }

    #[test]
    fn the_rows_of_a_category_are_together() {
        let mut categories = Row::ALL.map(Row::category).to_vec();
        categories.dedup();
        assert_eq!(categories, Row::CATEGORIES);
    }
}
