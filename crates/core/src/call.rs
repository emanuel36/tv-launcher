//! What the Xbox button, or Menu and View, do in each situation.

use crate::game::Status;
use crate::gesture::Gesture;

/// What is in front.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Front {
    Launcher,
    /// The game that the launcher follows.
    Game,
    /// Another program in full screen, such as Big Picture.
    FullScreen,
    Other,
}

/// What the agent does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reaction {
    Nothing,
    /// Tells the interface, which knows what is on its screen.
    Forward,
    /// Brings the interface to the front, and opens it first if needed.
    Show,
}

pub fn react(gesture: Gesture, front: Front, status: &Status) -> Reaction {
    let is_moving = matches!(status, Status::Opening(_) | Status::Closing(_));
    match (front, gesture) {
        (Front::Launcher, _) => Reaction::Forward,
        _ if is_moving => Reaction::Nothing,
        (Front::FullScreen, Gesture::XboxTap) => Reaction::Nothing,
        _ => Reaction::Show,
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::Stuck;

    #[test]
    fn the_table_of_the_design() {
        use Front::*;
        use Reaction::*;
        let id = || String::from("a");
        let moving = [Status::Opening(id()), Status::Closing(id())];
        let quiet = [
            Status::Idle,
            Status::TimedOut(id()),
            Status::Running(id()),
            Status::Stuck(id(), Stuck::StillOpen),
        ];
        let both = |front, status: &Status| {
            [Gesture::XboxTap, Gesture::MenuViewHold].map(|gesture| react(gesture, front, status))
        };
        for status in moving.iter().chain(&quiet) {
            assert_eq!(both(Launcher, status), [Forward, Forward]);
        }
        for status in &moving {
            for front in [Game, FullScreen, Other] {
                assert_eq!(both(front, status), [Nothing, Nothing], "{front:?}");
            }
        }
        for status in &quiet {
            assert_eq!(both(Game, status), [Show, Show]);
            assert_eq!(both(FullScreen, status), [Nothing, Show]);
            assert_eq!(both(Other, status), [Show, Show]);
        }
    }
}
