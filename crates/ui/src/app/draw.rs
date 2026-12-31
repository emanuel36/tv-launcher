//! Turns what each screen shows into what the window draws.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use slint::{ComponentHandle, Image, Model, ModelRc, SharedString, VecModel};
use tv_core::battery::{Battery, Pad, warns};
use tv_core::displays::Mode;
use tv_core::game::{Button, Kind, Status};
use tv_core::labels::Label;
use tv_core::rows::Row;
use tv_core::settings::Icons;
use tv_core::texts::{Language, Text, new_found, shown, text};
use tv_ui::images::{ClearPixels, Face, Request};
use tv_ui::screen::{COLUMNS, Item, Line, Seen, Tally, Title, Value, View};

use super::App;
use crate::{
    FileLine, GridCover, Hint, Look, MainWindow, PadCard, Pair, Recognized, Screen, SettingLine,
};

/// Width of a cover of the grid with the focus, and of the pictures of the other screens, in parts
/// of the width of the screen.
const THUMB: f32 = 0.112 * 1.07;
const PICTURE: f32 = 0.25;
/// Size of the text when it is large.
const LARGE: f32 = 1.14;
/// How many lines fit in the lists that may be longer than the screen. Of files, with normal and
/// with large text.
const FILES: [usize; 2] = [8, 7];
const DISPLAYS: usize = 5;

type Say<'a> = &'a dyn Fn(Label) -> SharedString;

/// The covers of the grid.
pub struct Grid {
    model: Rc<VecModel<GridCover>>,
    ids: Vec<String>,
    /// What was asked for, and the image as it is and with less color once they arrive.
    thumbs: HashMap<String, (Face, Option<[Image; 2]>)>,
    focused: usize,
}

impl Grid {
    pub fn new() -> Self {
        Self {
            model: Rc::default(),
            ids: Vec::new(),
            thumbs: HashMap::new(),
            focused: 0,
        }
    }

    /// The files of this game may be new even if their names are the same.
    pub fn forget(&mut self, id: &str) {
        self.thumbs.remove(id);
    }

    pub fn forget_all(&mut self) {
        self.thumbs.clear();
    }

    pub fn take(&mut self, id: &str, face: &Face, images: [ClearPixels; 2]) {
        if let Some((wanted, place)) = self.thumbs.get_mut(id)
            && wanted == face
        {
            let images = images.map(Image::from_rgba8);
            if let Some(index) = self.ids.iter().position(|it| it == id)
                && let Some(mut cover) = self.model.row_data(index)
            {
                [cover.image, cover.faded] = images.clone();
                self.model.set_row_data(index, cover);
            }
            *place = Some(images);
        }
    }

    /// Changes only what is different, so that the rest is not made again.
    fn show(&mut self, ids: Vec<String>, covers: Vec<GridCover>) {
        if ids == self.ids {
            for (index, cover) in covers.into_iter().enumerate() {
                if self.model.row_data(index).as_ref() != Some(&cover) {
                    self.model.set_row_data(index, cover);
                }
            }
        } else {
            self.ids = ids;
            self.model.set_vec(covers);
        }
    }
}

/// The first line on the screen of a list where only some fit, moved as little as possible.
#[derive(Default)]
pub struct Scroll(usize);

impl Scroll {
    fn follow(&mut self, focused: usize, count: usize, fit: usize) -> usize {
        let last = count.saturating_sub(fit);
        self.0 = self.0.clamp((focused + 1).saturating_sub(fit), focused);
        self.0 = self.0.min(last);
        self.0
    }
}

impl App {
    /// Puts on the window what is on the screen, and returns which one it is.
    pub(super) fn draw(&mut self, window: &MainWindow) -> Screen {
        let language = self.language();
        let say = |label: Label| SharedString::from(label.text(language));
        let write = |what: &Text| SharedString::from(text(language, what));
        self.draw_common(window, &say);
        let is_large = usize::from(self.screens.settings().large_text);
        match self.screens.view() {
            View::Home => Screen::Home,
            View::Opening(_) => {
                window.set_opening_note(SharedString::default());
                Screen::Opening
            }
            View::Closing(_) => {
                window.set_opening_note(write(&Text::ClosingGame));
                self.motion.art.jump(1.0);
                Screen::Opening
            }
            View::Menu {
                title,
                body,
                options,
                focused,
            } => {
                window.set_menu_title(write(&title));
                window.set_menu_body(body.as_ref().map(write).unwrap_or_default());
                window.set_menu_options(model(options.iter().map(write)));
                window.set_focused(focused as i32);
                Screen::Menu
            }
            View::Settings {
                category,
                on_tabs,
                title,
                note,
                lines,
                focused,
            } => {
                let categories = Row::CATEGORIES;
                let at = categories.iter().position(|it| *it == category);
                window.set_categories(model(categories.into_iter().map(say)));
                window.set_category(at.unwrap_or(0) as i32);
                window.set_settings_title(match &title {
                    Some(Title::Displays) => say(Label::KnownDisplays),
                    Some(Title::Display { name, .. }) => name.as_str().into(),
                    None => SharedString::default(),
                });
                window.set_settings_state(match title {
                    Some(Title::Display {
                        now, has_hdr_on, ..
                    }) => state(now, has_hdr_on).into(),
                    _ => SharedString::default(),
                });
                window.set_settings_note(match (note, category) {
                    (Some(note), _) => say(note),
                    // Asked for by the license of Slint.
                    (None, Label::System) => "Made with Slint".into(),
                    _ => SharedString::default(),
                });
                let first = self.scroll.follow(focused, lines.len(), DISPLAYS);
                let lines = lines.iter().skip(first).take(DISPLAYS);
                window.set_settings_lines(model(lines.map(|line| setting(line, &say))));
                window.set_on_tabs(on_tabs);
                window.set_focused(match on_tabs {
                    true => -1,
                    false => (focused - first) as i32,
                });
                Screen::Settings
            }
            View::Choose {
                tab,
                listed,
                focused,
                tally,
            } => {
                self.draw_grid(window, &listed, focused);
                window.set_tab(tab as i32);
                window.set_tally(match tally {
                    Tally::Shown(count) => shown(language, count).into(),
                    Tally::New(count) => new_found(language, count).into(),
                });
                self.draw_grid_texts(window, listed.get(focused).copied(), &say);
                Screen::Choose
            }
            View::Searching => {
                window.set_search_title(say(Label::Searching));
                window.set_search_body(say(Label::WhereItSearches));
                window.set_hints(model([hint(&["B"], write(&Text::Cancel))]));
                Screen::Searching
            }
            View::Add {
                path,
                items,
                focused,
                recognized,
            } => {
                window.set_add_title(say(Label::AddGame));
                window.set_path(match &path {
                    Some(path) => crumbs(path).into(),
                    None => say(Label::ChooseDrive),
                });
                let fit = FILES[is_large];
                let first = self.scroll.follow(focused, items.len(), fit);
                let lines = items.iter().skip(first).take(fit);
                window.set_files(model(lines.map(|item| file(item, &say))));
                window.set_focused((focused - first) as i32);
                window.set_is_recognized(recognized.is_some());
                if let Some(seen) = &recognized {
                    let notes = [Label::ImagesFound, Label::NoImages, Label::Program];
                    self.draw_picture(window, seen, notes, &say);
                }
                let action = match items.get(focused) {
                    Some(Item::Previous) => Some(Label::Open),
                    Some(Item::Entry(entry)) => match entry.kind {
                        Kind::Folder => Some(Label::Open),
                        Kind::Game | Kind::Program => Some(Label::Add),
                        Kind::Uninstaller => None,
                    },
                    None => None,
                };
                let back = match path {
                    Some(_) => Label::PreviousFolder,
                    None => Label::Back,
                };
                let hints = action.map(|action| hint(&["A"], say(action)));
                let hints = hints.into_iter().chain([hint(&["B"], say(back))]);
                window.set_hints(model(hints));
                Screen::Add
            }
            View::Added(seen) => {
                let notes = [Label::Added, Label::AddedWithoutImages, Label::Added];
                self.draw_picture(window, &seen, notes, &say);
                window.set_hints(model([
                    hint(&["A"], say(Label::PlayNow)),
                    hint(&["B"], say(Label::BackToGames)),
                ]));
                Screen::Added
            }
            View::Pads => {
                window.set_pads(pad_cards(self.screens.pads(), language));
                Screen::Pads
            }
        }
    }

    /// What is on several screens: the look, the hints of the main one and the controller.
    fn draw_common(&self, window: &MainWindow, say: Say) {
        let settings = self.screens.settings();
        let look = window.global::<Look>();
        look.set_text(if settings.large_text { LARGE } else { 1.0 });
        // Only controllers that work as those of Xbox are read, so automatic means its letters.
        look.set_shapes(settings.icons == Icons::PlayStation);
        look.set_still(settings.reduced);
        let write = |what: &Text| SharedString::from(text(self.language(), what));
        window.set_home_hints(model([
            hint(&["A"], write(&self.screens.hint())),
            hint(&["X"], say(Label::Options)),
            hint(&["M"], say(Label::Settings)),
            hint(&["V"], say(Label::Controller)),
            hint(&["B"], write(&Text::PowerOrExit)),
        ]));
        let pads = self.screens.pads();
        let last = pads.iter().find(|pad| pad.is_last).or(pads.first());
        window.set_controller(last.is_some());
        window.set_battery(last.map_or(0, bars));
        let is_opening = matches!(self.screens.status(), Status::Opening(_));
        let is_lost = self.screens.lost_settings();
        window.set_warns_battery(!is_lost);
        window.set_warning(match self.screens.view() {
            _ if is_lost => say(Label::SettingsLost),
            _ if !warns(pads, settings.battery_warning) => SharedString::default(),
            View::Home if !self.resting => say(Label::LowBatteryPlugIn),
            View::Opening(_) if is_opening => say(Label::LowBattery),
            _ => SharedString::default(),
        });
    }

    fn draw_grid(&mut self, window: &MainWindow, listed: &[usize], focused: usize) {
        let width = (window.window().size().width as f32 * THUMB).round() as u32;
        let found = self.screens.found();
        let found: Vec<_> = listed.iter().map(|index| &found[*index]).collect();
        for card in found.iter().map(|found| &found.card) {
            let face = Face::of(card);
            let has = self.grid.thumbs.get(&card.id);
            if has.is_none_or(|(asked, _)| *asked != face) {
                let _ = self.images.send(Request::Thumb {
                    id: card.id.clone(),
                    face: face.clone(),
                    width,
                });
                self.grid.thumbs.insert(card.id.clone(), (face, None));
            }
        }
        let cover = |found: &&tv_core::game::Found| {
            let images = self.grid.thumbs.get(&found.card.id);
            let [image, faded] = images.and_then(|it| it.1.clone()).unwrap_or_default();
            GridCover {
                name: found.card.name.as_str().into(),
                image,
                faded,
                named: found.card.art.cover.is_none(),
                on: found.is_shown,
                new: found.is_new,
            }
        };
        let covers = found.iter().map(cover).collect();
        let ids: Vec<String> = found.iter().map(|it| it.card.id.clone()).collect();
        let now = self.start.elapsed();
        let is_other_list = ids != self.grid.ids;
        self.grid.show(ids, covers);
        window.set_covers(ModelRc::from(self.grid.model.clone()));
        window.set_columns(COLUMNS as i32);

        // The row with the focus is the first one, until the last two are on the screen.
        let rows = listed.len().div_ceil(COLUMNS);
        let top = (focused / COLUMNS).min(rows.saturating_sub(2)) as f32;
        if is_other_list || self.motion.choose.target() == 0.0 {
            self.motion.top_row.jump(top);
            self.motion.grown.jump(1.0);
            window.set_cover_before(-1);
        } else {
            self.motion.top_row.go(now, top);
            if focused != self.grid.focused {
                window.set_cover_before(self.grid.focused as i32);
                self.motion.grown.jump(0.0);
                self.motion.grown.go(now, 1.0);
            }
        }
        self.grid.focused = focused;
        window.set_cover_focused(focused as i32);
    }

    fn draw_grid_texts(&self, window: &MainWindow, focused: Option<usize>, say: Say) {
        window.set_choose_title(say(Label::ChooseGames));
        let tabs = [Label::All, Label::Steam, Label::Programs];
        window.set_tabs(model(tabs.map(say)));
        window.set_new_text(say(Label::New));
        let focused = focused.map(|index| &self.screens.found()[index]);
        let name = focused.map_or("", |found| &found.card.name);
        window.set_cover_name(name.into());
        let toggle = focused.map(|found| match found.is_shown {
            true => hint(&["A"], say(Label::Remove)),
            false => hint(&["A"], say(Label::Show)),
        });
        window.set_hints(model(toggle.into_iter().chain([
            hint(&["LB", "RB"], say(Label::Category)),
            hint(&["Y"], say(Label::Search)),
            hint(&["X"], say(Label::AddGame)),
            hint(&["B"], say(Label::Done)),
        ])));
    }

    /// Shows a large picture of a game. The notes are for one with images, one without and one
    /// whose images were not looked for.
    fn draw_picture(&mut self, window: &MainWindow, seen: &Seen, notes: [Label; 3], say: Say) {
        let card = &seen.card;
        let has_cover = card.art.cover.is_some();
        let [with, without, unknown] = notes;
        let note = match (has_cover, seen.is_searched) {
            (true, _) => with,
            (false, true) => without,
            (false, false) => unknown,
        };
        window.set_recognized(Recognized {
            name: card.name.as_str().into(),
            note: say(note),
            named: !has_cover,
        });
        let face = Face::of(card);
        if self.picture.as_ref() != Some(&face) {
            window.set_picture(Image::default());
            self.picture_ticket += 1;
            let _ = self.images.send(Request::Picture {
                ticket: self.picture_ticket,
                face: face.clone(),
                width: (window.window().size().width as f32 * PICTURE).round() as u32,
            });
            self.picture = Some(face);
        }
    }
}

/// The button of a key of the controller, or of the keyboard.
impl From<crate::Pressed> for Button {
    fn from(pressed: crate::Pressed) -> Self {
        use crate::Pressed;
        match pressed {
            Pressed::Left => Self::Left,
            Pressed::Right => Self::Right,
            Pressed::Up => Self::Up,
            Pressed::Down => Self::Down,
            Pressed::A => Self::A,
            Pressed::B => Self::B,
            Pressed::X => Self::X,
            Pressed::Y => Self::Y,
            Pressed::L => Self::L,
            Pressed::R => Self::R,
            Pressed::Menu => Self::Menu,
            Pressed::View => Self::View,
        }
    }
}

fn model<T: Clone + 'static>(items: impl IntoIterator<Item = T>) -> ModelRc<T> {
    ModelRc::from(Rc::new(items.into_iter().collect::<VecModel<T>>()))
}

fn hint(keys: &[&str], text: SharedString) -> Hint {
    let keys = model(keys.iter().map(|key| SharedString::from(*key)));
    Hint { keys, text }
}

fn setting(line: &Line, say: Say) -> SettingLine {
    let automatic = |label, text: String| format!("{} · {text}", say(label)).into();
    let mode = Label::AutomaticMode;
    let value = match line.value {
        Value::Label(label) | Value::Fixed(label) => say(label),
        Value::Opens(count) => count.to_string().into(),
        Value::Display { opens_here: true } => say(Label::OpensHere),
        Value::Display { opens_here: false } => SharedString::default(),
        Value::AutomaticSize(width, height) => automatic(mode, format!("{width} × {height}")),
        Value::AutomaticRate(hz) => automatic(mode, format!("{hz} Hz")),
        Value::AutomaticHdr => automatic(Label::Automatic, say(Label::On).into()),
        Value::Size(width, height) => format!("{width} × {height}").into(),
        Value::Rate(hz) => format!("{hz} Hz").into(),
    };
    let opens = matches!(line.value, Value::Opens(_) | Value::Display { .. });
    SettingLine {
        name: line.label.map_or_else(|| line.name.as_str().into(), say),
        note: line.note.map(say).unwrap_or_default(),
        value,
        opens,
        fixed: matches!(line.value, Value::Fixed(_)),
    }
}

/// How a display is now, such as `4K, 60 Hz, HDR`, or nothing if it is not known.
fn state(now: Mode, has_hdr_on: bool) -> String {
    let size = match (now.width, now.height) {
        (0, _) => return String::new(),
        (3840, 2160) => "4K".to_owned(),
        (width, height) => format!("{width} × {height}"),
    };
    let hdr = if has_hdr_on { ", HDR" } else { "" };
    format!("{size}, {} Hz{hdr}", now.hz)
}

fn file(item: &Item, say: Say) -> FileLine {
    match item {
        Item::Previous => FileLine {
            name: say(Label::PreviousFolder),
            note: SharedString::default(),
            folder: true,
            dim: true,
        },
        Item::Entry(entry) => FileLine {
            name: entry.name.as_str().into(),
            note: match entry.kind {
                Kind::Folder => SharedString::default(),
                Kind::Game => say(Label::Game),
                Kind::Program => say(Label::Program),
                Kind::Uninstaller => say(Label::Uninstaller),
            },
            folder: entry.kind == Kind::Folder,
            dim: entry.kind == Kind::Uninstaller,
        },
    }
}

/// The folders down to this one, such as `D: › Games › Doom`.
fn crumbs(path: &Path) -> String {
    let parts: Vec<PathBuf> = path.ancestors().map(Path::to_owned).collect();
    let name = |path: &PathBuf| match path.file_name() {
        Some(name) => name.to_string_lossy().into_owned(),
        None => path.to_string_lossy().trim_end_matches('\\').to_owned(),
    };
    let names: Vec<String> = parts.iter().rev().map(name).collect();
    names.join(" › ")
}

/// From 1 to 4, or 0 if the controller does not tell.
fn bars(pad: &Pad) -> i32 {
    match pad.battery {
        Battery::Unknown => 0,
        Battery::Level(level) => i32::from(level) + 1,
    }
}

fn pad_cards(pads: &[Pad], language: Language) -> ModelRc<PadCard> {
    let say = |label: Label| SharedString::from(label.text(language));
    if pads.is_empty() {
        return model([PadCard {
            title: say(Label::NoController),
            note: say(Label::PressItsButton),
            level: 0,
            lines: ModelRc::default(),
        }]);
    }
    let is_only = pads.len() == 1;
    let card = |(index, pad): (usize, &Pad)| {
        let name = Label::XboxController.text(language);
        let title = match is_only {
            true => name.to_owned(),
            false => format!("{} · {name}", index + 1),
        };
        let level = match pad.battery {
            Battery::Unknown => None,
            Battery::Level(0) => Some(Label::AlmostEmpty),
            Battery::Level(1) => Some(Label::Low),
            Battery::Level(2) => Some(Label::Medium),
            Battery::Level(_) => Some(Label::High),
        };
        let pair = |name: Label, value: SharedString| Pair {
            name: say(name),
            value,
        };
        let mut lines: Vec<Pair> = Vec::new();
        lines.extend(level.map(|level| pair(Label::Battery, say(level))));
        if pad.is_last || is_only {
            lines.push(pair(Label::Drift, drift(pad.drift, language).into()));
            lines.push(pair(Label::ThisSession, lasted(pad.minutes).into()));
        }
        PadCard {
            title: title.into(),
            // Only one with batteries tells its level.
            note: level.map(|_| say(Label::Wireless)).unwrap_or_default(),
            level: bars(pad),
            lines: model(lines),
        }
    };
    model(pads.iter().enumerate().map(card))
}

fn drift(drift: Option<[u8; 2]>, language: Language) -> String {
    let (left, right) = match language {
        Language::English => ("L", "R"),
        Language::Portuguese => ("E", "D"),
        Language::Spanish => ("I", "D"),
    };
    // It takes two seconds without touching the sticks.
    drift.map_or("–".into(), |[a, b]| format!("{left} {a}% · {right} {b}%"))
}

/// Such as `1 h 20`, or `5 min`.
fn lasted(minutes: u32) -> String {
    match minutes / 60 {
        0 => format!("{minutes} min"),
        hours => format!("{hours} h {:02}", minutes % 60),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_moves_as_little_as_possible() {
        let mut scroll = Scroll::default();
        let mut first = |focused, count| scroll.follow(focused, count, 8);
        assert_eq!([first(0, 3), first(2, 3)], [0, 0]);
        assert_eq!([first(7, 20), first(8, 20), first(19, 20)], [0, 1, 12]);
        assert_eq!([first(13, 20), first(12, 20), first(11, 20)], [12, 12, 11]);
        // Another folder.
        assert_eq!([first(1, 2), first(0, 0)], [0, 0]);
    }

    #[test]
    fn writes_paths_and_times() {
        assert_eq!(crumbs(Path::new(r"D:\Games\Doom")), "D: › Games › Doom");
        assert_eq!(crumbs(Path::new(r"C:\")), "C:");
        assert_eq!([lasted(0), lasted(59)], ["0 min", "59 min"]);
        assert_eq!([lasted(60), lasted(205)], ["1 h 00", "3 h 25"]);
        assert_eq!(drift(Some([1, 2]), Language::Portuguese), "E 1% · D 2%");
    }
}
