//! Games, and the messages between the agent and the interface.

use std::path::PathBuf;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::battery::Pad;
use crate::displays::{Abilities, Picture};
use crate::rows::Row;
use crate::settings::Settings;

/// An installed game. Times are in Unix seconds.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Game {
    /// Safe to use as a file name, and the same on every start.
    pub id: String,
    pub name: String,
    pub folder: PathBuf,
    pub launch: Launch,
    pub minutes: Option<u32>,
    pub last_played: Option<u64>,
}

/// How a game is opened.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Launch {
    /// By Steam, with the id of the game there.
    Steam(u32),
    Program(PathBuf),
}

/// What the interface needs to know about a game.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Card {
    pub id: String,
    pub name: String,
    pub minutes: Option<u32>,
    pub last_played: Option<u64>,
    pub from_steam: bool,
    /// The icon of its program, for when there is no cover.
    pub icon: Option<PathBuf>,
    pub art: Art,
}

/// Something that the launcher can show, for the user to choose.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Found {
    pub card: Card,
    pub is_shown: bool,
    /// The last search brought it.
    pub is_new: bool,
}

/// A line of a folder of the PC.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    pub name: String,
    pub path: PathBuf,
    pub kind: Kind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    Folder,
    /// The program that is most likely the game of its folder.
    Game,
    Program,
    Uninstaller,
}

/// Images of a game, as files that are ready to show.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Art {
    pub cover: Option<PathBuf>,
    /// Blurred and darkened, for behind the row.
    pub background: Option<PathBuf>,
    /// Fills the screen while the game opens.
    pub full: Option<PathBuf>,
    pub color: [u8; 3],
}

impl Default for Art {
    fn default() -> Self {
        Self {
            cover: None,
            background: None,
            full: None,
            color: [0x5a, 0x60, 0x70],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Button {
    Left,
    Right,
    Up,
    Down,
    A,
    B,
    X,
    Y,
    /// The ones above the triggers.
    L,
    R,
    Menu,
    View,
}

/// What happens to the game that was opened, by its id.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Status {
    #[default]
    Idle,
    Opening(String),
    /// It did not show a window in time, but it may still do so.
    TimedOut(String),
    Running(String),
    /// It was asked to close.
    Closing(String),
    /// It was asked to close and is still there.
    Stuck(String, Stuck),
}

/// Why a game did not close.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Stuck {
    /// It does not answer Windows.
    Frozen,
    /// It answers, so it may be asking something in its own picture.
    StillOpen,
    /// Windows does not allow ending it.
    Denied,
}

/// From the agent to the interface.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum ToUi {
    Games(Vec<Card>),
    Art {
        id: String,
        art: Art,
    },
    Status(Status),
    /// The game with this id was closed.
    Ended(String),
    Press(Button),
    /// The controllers that are connected.
    Pads(Vec<Pad>),
    Settings(Box<Settings>),
    /// The file of the settings had an error, so they are those of a new launcher.
    SettingsLost,
    /// What each display that is connected can show.
    Connected(Vec<Abilities>),
    /// The new picture is there, and goes back in this many seconds if the user does not answer. 0
    /// when it went back.
    Trial(u32),
    /// The display did not accept the new picture.
    PictureRefused,
    /// Everything that can be shown. `Games` only has what is.
    Found(Vec<Found>),
    /// A search ended, with this many new things.
    Searched(usize),
    /// What is in a folder, or the drives without one.
    Folder {
        path: Option<PathBuf>,
        entries: Vec<Entry>,
    },
    /// What a program is, and whether its images were already looked for in the store.
    Recognized {
        path: PathBuf,
        card: Card,
        is_searched: bool,
    },
    /// The program that was asked for is a game of the launcher now.
    Added {
        path: PathBuf,
        card: Card,
    },
    /// Asks the interface to put this window in front, which only the program in front may do.
    Front(isize),
    /// The user tapped the Xbox button, or held Menu and View, with the interface in front.
    Call,
    /// The interface comes to the front over a running game, and shows its menu.
    Paused,
    /// The user asked for this screen outside the interface.
    GoTo(Section),
}

/// A screen that opens from outside the interface.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Section {
    Settings,
    ChooseGames,
}

/// What the user can do to the PC.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Power {
    Sleep,
    ShutDown,
}

/// From the interface to the agent.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum FromUi {
    Ready,
    Power(Power),
    Play(String),
    BigPicture,
    /// Asks the running game to close.
    Close,
    /// Asks the running game to close, and then opens this one.
    Switch(String),
    KeepWaiting,
    /// Ends the running game without asking it.
    ForceClose,
    Exit,
    /// Sets a row of the settings to one of its values.
    Set(Row, usize),
    /// Whether to open by itself on the display with this id.
    Auto(String, bool),
    /// Shows this picture on the display with this id, and asks whether it is good.
    Picture(String, Picture),
    /// The answer to that.
    KeepPicture(bool),
    /// Whether the launcher shows this game.
    Show(String, bool),
    /// The user finished the first use.
    SetUp,
    Search,
    /// Asks for what is in a folder, or for the drives.
    Browse(Option<PathBuf>),
    /// Asks what a program is.
    Look(PathBuf),
    Add(PathBuf),
    /// Whether the card of the controller is on the screen, so that it needs fresh numbers.
    Watch(bool),
}

/// Writes a message as a single line, with its line break.
pub fn to_line(message: &impl Serialize) -> String {
    // The only way for this to fail is a path that is not valid Unicode, and art has none.
    let mut line = serde_json::to_string(message).expect("messages can be written");
    line.push('\n');
    line
}

/// Reads a line, or returns `None` if it is not a message.
pub fn from_line<T: DeserializeOwned>(line: &str) -> Option<T> {
    serde_json::from_str(line.trim()).ok()
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::displays::Mode;

    #[test]
    fn messages_survive_the_trip() {
        let art = Art {
            cover: Some(r"C:\art\a.jpg".into()),
            ..Art::default()
        };
        let card = Card {
            id: "steam-1".into(),
            name: "Two\nlines".into(),
            minutes: Some(90),
            last_played: None,
            from_steam: true,
            icon: None,
            art: art.clone(),
        };
        let path = PathBuf::from(r"D:\Games");
        let id = String::from("steam-1");
        let to_ui = [
            ToUi::Games(vec![card.clone()]),
            ToUi::Found(vec![Found {
                card: card.clone(),
                is_shown: true,
                is_new: false,
            }]),
            ToUi::Folder {
                path: Some(path.clone()),
                entries: vec![Entry {
                    name: "a.exe".into(),
                    path: path.join("a.exe"),
                    kind: Kind::Game,
                }],
            },
            ToUi::Recognized {
                path: path.clone(),
                card: card.clone(),
                is_searched: true,
            },
            ToUi::Added {
                path: path.clone(),
                card,
            },
            ToUi::Searched(2),
            ToUi::Settings(Box::default()),
            ToUi::Connected(vec![Abilities {
                modes: vec![Mode::default()],
                native: (1, 2),
                hdr: Some(true),
                ..Abilities::default()
            }]),
            ToUi::Trial(10),
            ToUi::PictureRefused,
            ToUi::Art {
                id: id.clone(),
                art,
            },
            ToUi::Status(Status::Idle),
            ToUi::Status(Status::Opening(id.clone())),
            ToUi::Status(Status::TimedOut(id.clone())),
            ToUi::Status(Status::Running(id.clone())),
            ToUi::Status(Status::Closing(id.clone())),
            ToUi::Status(Status::Stuck(id.clone(), Stuck::Frozen)),
            ToUi::Ended(id.clone()),
            ToUi::Call,
            ToUi::Paused,
            ToUi::GoTo(Section::ChooseGames),
            ToUi::Press(Button::Left),
            ToUi::Pads(vec![Pad::default()]),
            ToUi::Front(-5),
        ];
        for message in to_ui {
            let line = to_line(&message);
            assert_eq!(line.matches('\n').count(), 1);
            assert_eq!(from_line(&line), Some(message));
        }
        for message in [
            FromUi::Ready,
            FromUi::Play(id.clone()),
            FromUi::BigPicture,
            FromUi::Close,
            FromUi::Switch(id),
            FromUi::KeepWaiting,
            FromUi::ForceClose,
            FromUi::Exit,
            FromUi::Set(Row::Language, 2),
            FromUi::Auto("TV".into(), true),
            FromUi::Picture(
                "TV".into(),
                Picture {
                    size: Some((1, 2)),
                    ..Picture::default()
                },
            ),
            FromUi::KeepPicture(true),
            FromUi::Show("steam-1".into(), false),
            FromUi::SetUp,
            FromUi::Search,
            FromUi::Browse(None),
            FromUi::Look(path.clone()),
            FromUi::Add(path),
            FromUi::Watch(true),
        ] {
            assert_eq!(from_line(&to_line(&message)), Some(message));
        }
    }

    #[test]
    fn a_broken_line_is_ignored() {
        assert_eq!(from_line::<ToUi>("{\"Pre"), None);
    }
}
