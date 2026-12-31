use tv_core::battery::Battery;
use tv_core::displays::{Abilities, Mode, Picture};
use tv_core::game::Button::{Down, L, R, Up, Y};
use tv_core::game::{Art, Entry, Kind, Power, Section};
use tv_core::settings::Known;

use super::*;

fn card(id: &str) -> Card {
    Card {
        id: id.into(),
        name: id.to_uppercase(),
        minutes: None,
        last_played: None,
        from_steam: id != "pc",
        icon: None,
        art: Art::default(),
    }
}

/// The main screen with these games.
fn with(ids: &[&str]) -> Screens {
    let mut screens = Screens::new();
    screens.receive(ToUi::Games(ids.iter().map(|id| card(id)).collect()));
    screens
}

fn opening(id: &str) -> ToUi {
    ToUi::Status(Status::Opening(id.into()))
}

fn running(id: &str) -> ToUi {
    ToUi::Status(Status::Running(id.into()))
}

fn press(screens: &mut Screens, buttons: &[Button]) -> Option<FromUi> {
    buttons
        .iter()
        .fold(None, |_, button| screens.press(*button))
}

/// The title and the options of the menu, and which one has the focus.
#[track_caller]
fn menu(screens: &Screens) -> (Text, Vec<Text>, usize) {
    match screens.view() {
        View::Menu {
            title,
            options,
            focused,
            ..
        } => (title, options, focused),
        other => panic!("{other:?} is not a menu"),
    }
}

#[test]
fn the_row_loops_from_3_games_on() {
    let mut two = with(&["a", "b"]);
    press(&mut two, &[Left]);
    assert_eq!(two.selected(), 0);
    press(&mut two, &[Right, Right]);
    assert_eq!(two.selected(), 1);
    let mut three = with(&["a", "b", "c"]);
    press(&mut three, &[Left]);
    assert_eq!(three.selected(), 2);
    press(&mut three, &[Right]);
    assert_eq!(three.selected(), 0);
}

#[test]
fn a_plays_and_b_goes_home() {
    let mut screens = with(&["a", "b"]);
    assert_eq!(
        press(&mut screens, &[Right, A]),
        Some(FromUi::Play("b".into()))
    );
    assert_eq!(screens.view(), View::Opening(1));
    assert_eq!(press(&mut screens, &[A]), None);
    assert_eq!(press(&mut screens, &[B]), None);
    assert_eq!(screens.view(), View::Home);
    assert_eq!(screens.note(), Some(Text::Opening));
    assert_eq!(screens.hint(), Text::SeeItOpening);
    assert_eq!(press(&mut screens, &[A]), None);
    assert_eq!(screens.view(), View::Opening(1));
}

#[test]
fn b_on_the_main_screen_offers_to_exit() {
    let mut screens = with(&["a"]);
    press(&mut screens, &[B]);
    let options = vec![Text::Sleep, Text::ShutDown, Text::ExitLauncher];
    assert_eq!(menu(&screens), (Text::WhatToDo, options, 0));
    press(&mut screens, &[Up, Down, Down, Down]);
    assert_eq!(menu(&screens).2, 2);
    assert_eq!(press(&mut screens, &[B]), None);
    assert_eq!(screens.view(), View::Home);
    let exits = press(&mut screens, &[B, Down, Down, A]);
    assert_eq!(exits, Some(FromUi::Exit));
}

#[test]
fn sleep_acts_at_once_without_a_game() {
    let mut screens = with(&["a"]);
    let sleep = Some(FromUi::Power(Power::Sleep));
    assert_eq!(press(&mut screens, &[B, A]), sleep);
    assert_eq!(screens.view(), View::Home);
    let shut_down = Some(FromUi::Power(Power::ShutDown));
    assert_eq!(press(&mut screens, &[B, Down, A]), shut_down);
}

#[test]
fn sleep_and_shut_down_ask_with_a_game() {
    let asks = [
        (&[B, A][..], Text::SleepQuestion, Text::Sleep, Power::Sleep),
        (
            &[B, Down, A],
            Text::ShutDownQuestion,
            Text::ShutDown,
            Power::ShutDown,
        ),
    ];
    for status in [opening("a"), running("a")] {
        for (buttons, question, option, power) in asks.clone() {
            let mut screens = with(&["a"]);
            screens.receive(status.clone());
            assert_eq!(press(&mut screens, buttons), None);
            let options = vec![Text::Cancel, option];
            assert_eq!(menu(&screens), (question, options, 0));
            let answer = press(&mut screens, &[Down, A]);
            assert_eq!(answer, Some(FromUi::Power(power)));
        }
    }
}

#[test]
fn b_goes_back_to_the_power_menu() {
    for leave in [A, B] {
        let mut screens = with(&["a"]);
        screens.receive(running("a"));
        press(&mut screens, &[B, A]);
        assert_eq!(press(&mut screens, &[leave]), None);
        assert_eq!(menu(&screens).0, Text::WhatToDo);
        // The question makes no sense once the game ended.
        press(&mut screens, &[A]);
        screens.receive(ToUi::Status(Status::Idle));
        assert_eq!(screens.view(), View::Home);
    }
}

#[test]
fn another_game_waits_for_the_one_that_opens() {
    let mut screens = with(&["a", "b"]);
    screens.receive(opening("a"));
    assert_eq!(press(&mut screens, &[Right, A]), None);
    let options = vec![Text::SeeItOpening, Text::Cancel];
    assert_eq!(menu(&screens), (Text::StillOpening("A".into()), options, 0));
    press(&mut screens, &[A]);
    assert_eq!((screens.view(), screens.selected()), (View::Opening(0), 0));
    // The question goes away when it no longer makes sense.
    press(&mut screens, &[B, Right, A]);
    screens.receive(ToUi::Status(Status::Idle));
    assert_eq!(screens.view(), View::Home);
}

#[test]
fn another_game_waits_for_the_one_that_runs() {
    let mut screens = with(&["a", "b"]);
    screens.receive(running("a"));
    assert_eq!(screens.note(), Some(Text::Running));
    assert_eq!(screens.hint(), Text::Resume);
    assert_eq!(press(&mut screens, &[Right, A]), None);
    let options = vec![
        Text::ResumeGame("A".into()),
        Text::CloseAndOpen,
        Text::Cancel,
    ];
    assert_eq!(menu(&screens), (Text::StillOpen("A".into()), options, 0));
    assert_eq!(press(&mut screens, &[A]), Some(FromUi::Play("a".into())));
    assert_eq!((screens.view(), screens.selected()), (View::Home, 0));
    assert_eq!(press(&mut screens, &[A]), Some(FromUi::Play("a".into())));
}

#[test]
fn a_game_that_starts_to_run_closes_menus_and_keeps_its_art() {
    let mut screens = with(&["a", "b"]);
    press(&mut screens, &[A]);
    screens.receive(running("a"));
    assert_eq!(screens.view(), View::Opening(0));
    // Said again when the interface comes to the front, as the game is gone or minimized.
    screens.receive(running("a"));
    assert_eq!(screens.view(), View::Home);
    let mut screens = with(&["a", "b"]);
    press(&mut screens, &[A, B, Right, A]);
    screens.receive(running("a"));
    assert_eq!((screens.view(), screens.selected()), (View::Home, 0));
}

#[test]
fn a_game_that_did_not_open_is_told_from_any_screen() {
    let mut screens = with(&["a", "b", "pc"]);
    press(&mut screens, &[A, B, Right, B]);
    screens.receive(ToUi::Status(Status::TimedOut("a".into())));
    assert_eq!(screens.selected(), 0);
    let options = vec![Text::OpenBigPicture, Text::TryAgain, Text::Back];
    assert_eq!(menu(&screens), (Text::DidNotOpen("A".into()), options, 0));
    let mut again = screens.clone();
    assert_eq!(
        press(&mut again, &[Down, A]),
        Some(FromUi::Play("a".into()))
    );
    assert_eq!(again.view(), View::Opening(0));
    assert_eq!(press(&mut screens, &[A]), Some(FromUi::BigPicture));
    assert_eq!(screens.view(), View::Home);
    // It can be tried again from the main screen too.
    assert_eq!(press(&mut screens, &[A]), Some(FromUi::Play("a".into())));

    screens.receive(ToUi::Status(Status::TimedOut("pc".into())));
    assert_eq!(menu(&screens).1, [Text::TryAgain, Text::Back]);
    let View::Menu { body, .. } = screens.view() else {
        unreachable!()
    };
    assert_eq!(body, None);
    press(&mut screens, &[Down, A]);
    assert_eq!(screens.view(), View::Home);
}

#[test]
fn the_end_of_a_game_selects_it() {
    let mut screens = with(&["a", "b", "c"]);
    press(&mut screens, &[Right, A]);
    screens.receive(running("b"));
    press(&mut screens, &[B, Right]);
    screens.receive(ToUi::Ended("b".into()));
    assert_eq!((screens.view(), screens.selected()), (View::Home, 1));
    assert_eq!(screens.note(), None);
}

#[test]
fn news_keep_the_selected_game() {
    let mut screens = with(&["a", "b", "c"]);
    press(&mut screens, &[Right]);
    screens.receive(ToUi::Games(["c", "a", "b"].map(card).into()));
    assert_eq!(screens.selected(), 2);
    let art = Art {
        color: [1, 2, 3],
        ..Art::default()
    };
    screens.receive(ToUi::Art {
        id: "b".into(),
        art: art.clone(),
    });
    assert_eq!((screens.selected(), &screens.games()[2].art), (2, &art));
    // One that is gone leaves the place to another.
    screens.receive(ToUi::Games(vec![card("a")]));
    assert_eq!(screens.selected(), 0);
}

fn stuck(id: &str, stuck: Stuck) -> ToUi {
    ToUi::Status(Status::Stuck(id.into(), stuck))
}

fn closing(id: &str) -> ToUi {
    ToUi::Status(Status::Closing(id.into()))
}

/// The menu of the running game `a`, with `b` next to it.
fn paused() -> Screens {
    let mut screens = with(&["a", "b"]);
    screens.receive(running("a"));
    screens.receive(ToUi::Paused);
    screens
}

/// The menu of a game that did not close, for this reason.
fn not_closed(why: Stuck) -> Screens {
    let mut screens = paused();
    press(&mut screens, &[Down, A, Down, A]);
    screens.receive(stuck("a", why));
    screens
}

#[test]
fn the_menu_of_a_running_game() {
    let screens = paused();
    let options = vec![Text::Resume, Text::CloseGame, Text::SeeOtherGames];
    assert_eq!(menu(&screens), (Text::IsOpen("A".into()), options, 0));
    let play = Some(FromUi::Play("a".into()));
    assert_eq!(press(&mut screens.clone(), &[A]), play);
    for leave in [&[Down, Down, A][..], &[B]] {
        let mut screens = screens.clone();
        assert_eq!(press(&mut screens, leave), None);
        assert_eq!(screens.view(), View::Home);
    }
    // It comes back over any other screen of the launcher, but only for a running game.
    let mut screens = with(&["a"]);
    press(&mut screens, &[B]);
    screens.receive(ToUi::Paused);
    assert_eq!(menu(&screens).0, Text::WhatToDo);
    screens.receive(running("a"));
    screens.receive(ToUi::Paused);
    screens.receive(running("a"));
    assert_eq!(menu(&screens).0, Text::IsOpen("A".into()));
}

#[test]
fn closing_asks_first() {
    let mut screens = paused();
    assert_eq!(press(&mut screens, &[Down, A]), None);
    let options = vec![Text::Cancel, Text::CloseGame];
    assert_eq!(
        menu(&screens),
        (Text::CloseQuestion("A".into()), options, 0)
    );
    for back in [A, B] {
        let mut screens = screens.clone();
        assert_eq!(press(&mut screens, &[back]), None);
        assert_eq!(menu(&screens).0, Text::IsOpen("A".into()));
    }
    assert_eq!(press(&mut screens, &[Down, A]), Some(FromUi::Close));
    assert_eq!(screens.view(), View::Closing(0));
}

#[test]
fn closing_ignores_buttons() {
    let mut screens = paused();
    press(&mut screens, &[Down, A, Down, A]);
    for button in [Left, Right, Up, Down, A, B] {
        assert_eq!(press(&mut screens, &[button]), None);
        assert_eq!(screens.view(), View::Closing(0));
    }
    assert_eq!(screens.call(), None);
    assert_eq!(screens.view(), View::Closing(0));
}

#[test]
fn a_game_that_does_not_close() {
    let (name, play) = (|| "A".into(), Some(FromUi::Play("a".into())));
    let screens = not_closed(Stuck::Frozen);
    let options = vec![Text::KeepWaiting, Text::ForceClose];
    assert_eq!(menu(&screens), (Text::NotResponding(name()), options, 0));
    for wait in [A, B] {
        let mut screens = screens.clone();
        assert_eq!(press(&mut screens, &[wait]), Some(FromUi::KeepWaiting));
        assert_eq!(screens.view(), View::Closing(0));
    }
    let force = press(&mut screens.clone(), &[Down, A]);
    assert_eq!(force, Some(FromUi::ForceClose));

    let screens = not_closed(Stuck::StillOpen);
    let options = vec![Text::KeepWaiting, Text::SeeTheGame, Text::ForceClose];
    assert_eq!(menu(&screens), (Text::StillOpen(name()), options, 0));
    assert_eq!(press(&mut screens.clone(), &[B]), Some(FromUi::KeepWaiting));
    assert_eq!(press(&mut screens.clone(), &[Down, A]), play);
    let force = press(&mut screens.clone(), &[Down, Down, A]);
    assert_eq!(force, Some(FromUi::ForceClose));

    let mut screens = not_closed(Stuck::Denied);
    let options = vec![Text::SeeTheGame, Text::Back];
    assert_eq!(menu(&screens), (Text::CannotClose(name()), options, 0));
    assert_eq!(press(&mut screens.clone(), &[A]), play);
    assert_eq!(press(&mut screens, &[B]), None);
    // On the main screen, it is a running game like any other.
    assert_eq!(screens.view(), View::Home);
    assert_eq!(
        (screens.note(), screens.hint()),
        (Some(Text::Running), Text::Resume)
    );
    assert_eq!(press(&mut screens, &[A]), play);
}

#[test]
fn a_call_goes_back_to_the_game() {
    let play = Some(FromUi::Play("a".into()));
    assert_eq!(paused().call(), play);
    assert_eq!(not_closed(Stuck::StillOpen).call(), play);
    assert_eq!(not_closed(Stuck::Denied).call(), play);
    let mut frozen = not_closed(Stuck::Frozen);
    assert_eq!(frozen.call(), None);
    assert_eq!(menu(&frozen).0, Text::NotResponding("A".into()));
}

#[test]
fn a_call_leaves_the_other_menus() {
    let mut power = with(&["a", "b"]);
    assert_eq!(power.call(), None);
    assert_eq!(power.view(), View::Home);
    press(&mut power, &[B]);
    assert_eq!(power.call(), None);
    assert_eq!(power.view(), View::Home);
    let mut confirm = paused();
    press(&mut confirm, &[Down, A]);
    assert_eq!(confirm.call(), None);
    assert_eq!(confirm.view(), View::Home);
    // Nothing while a game opens.
    let mut opens = with(&["a", "b"]);
    press(&mut opens, &[A]);
    assert_eq!(opens.call(), None);
    assert_eq!(opens.view(), View::Opening(0));
}

#[test]
fn the_end_leaves_every_menu() {
    let mut confirm = paused();
    press(&mut confirm, &[Down, A]);
    let mut switch = paused();
    press(&mut switch, &[B, Right, A]);
    let mut closes = paused();
    press(&mut closes, &[Down, A, Down, A]);
    let menus = [
        paused(),
        confirm,
        switch,
        closes,
        not_closed(Stuck::Frozen),
        not_closed(Stuck::StillOpen),
        not_closed(Stuck::Denied),
    ];
    for mut screens in menus {
        screens.receive(ToUi::Ended("a".into()));
        assert_eq!((screens.view(), screens.selected()), (View::Home, 0));
        // A opens it again, and nothing is said about the one that ended.
        assert_eq!(press(&mut screens, &[A]), Some(FromUi::Play("a".into())));
        assert_eq!(screens.view(), View::Opening(0));
    }
}

#[test]
fn the_other_game_opens_after_the_first() {
    let mut screens = with(&["a", "b"]);
    screens.receive(running("a"));
    press(&mut screens, &[Right, A]);
    assert_eq!(
        press(&mut screens, &[Down, A]),
        Some(FromUi::Switch("b".into()))
    );
    assert_eq!((screens.view(), screens.selected()), (View::Closing(0), 0));
    screens.receive(closing("a"));
    assert_eq!(screens.view(), View::Closing(0));
    let mut after_force = screens.clone();
    after_force.receive(stuck("a", Stuck::Frozen));
    for mut screens in [screens, after_force] {
        screens.receive(opening("b"));
        assert_eq!((screens.view(), screens.selected()), (View::Opening(1), 1));
    }
}

fn found(id: &str, is_shown: bool) -> Found {
    Found {
        card: card(id),
        is_shown,
        is_new: false,
    }
}

/// The main screen with `count` games found, where only the first is shown.
fn chosen(count: usize) -> Screens {
    let mut screens = with(&["0"]);
    screens.receive(ToUi::Settings(Box::new(Settings {
        is_set_up: true,
        ..Settings::default()
    })));
    let all = (0..count).map(|id| found(&id.to_string(), id == 0));
    screens.receive(ToUi::Found(all.collect()));
    screens
}

/// The category, the lines and the focus of the settings.
#[track_caller]
fn rows(screens: &Screens) -> (Label, Vec<Line>, usize) {
    match screens.view() {
        View::Settings {
            category,
            lines,
            focused,
            ..
        } => (category, lines, focused),
        other => panic!("{other:?} is not the settings"),
    }
}

/// The tab, how many there are in it, the focus and the count.
#[track_caller]
fn grid(screens: &Screens) -> (usize, usize, usize, Tally) {
    match screens.view() {
        View::Choose {
            tab,
            listed,
            focused,
            tally,
        } => (tab, listed.len(), focused, tally),
        other => panic!("{other:?} is not the grid"),
    }
}

#[test]
fn without_games_offers_to_choose() {
    let mut screens = Screens::new();
    assert_eq!(screens.view(), View::Home);
    assert_eq!(press(&mut screens, &[A]), None);
    screens.receive(ToUi::Games(Vec::new()));
    let options = vec![Text::ChooseGames, Text::OpenSettings];
    assert_eq!(menu(&screens), (Text::NoGames, options, 0));
    let mut settings = screens.clone();
    press(&mut settings, &[Down, Down]);
    assert_eq!(menu(&settings).2, 1);
    press(&mut settings, &[A]);
    assert_eq!(rows(&settings).2, 0);
    // It can still be left, and it goes away with the first game.
    let exits = press(&mut screens.clone(), &[B, Down, Down, A]);
    assert_eq!(exits, Some(FromUi::Exit));
    press(&mut screens, &[A]);
    assert_eq!(grid(&screens).1, 0);
    assert_eq!(press(&mut screens, &[A, Down, Right]), None);
    screens.receive(ToUi::Games(vec![card("a")]));
    screens.call();
    assert_eq!(screens.view(), View::Home);
}

/// Whether the focus of the settings is on the tabs.
#[track_caller]
fn on_tabs(screens: &Screens) -> bool {
    match screens.view() {
        View::Settings { on_tabs, .. } => on_tabs,
        other => panic!("{other:?} is not the settings"),
    }
}

#[test]
fn lb_and_rb_change_the_category() {
    let mut screens = chosen(3);
    press(&mut screens, &[Button::Menu]);
    let (category, lines, focused) = rows(&screens);
    assert_eq!((category, lines.len(), focused), (Label::Display, 2, 0));
    press(&mut screens, &[Down, Down, R]);
    let (category, lines, focused) = rows(&screens);
    assert_eq!((category, focused), (Label::Games, 0));
    assert_eq!(lines[1].value, Value::Opens(1));
    assert!(!on_tabs(&screens));
    // It goes around, on both sides.
    press(&mut screens, &[L, L]);
    assert_eq!(rows(&screens).0, Label::System);
    press(&mut screens, &[R]);
    assert_eq!(rows(&screens).0, Label::Display);
    for close in [B, Button::Menu] {
        let mut screens = screens.clone();
        press(&mut screens, &[close]);
        assert_eq!(screens.view(), View::Home);
    }
}

#[test]
fn up_from_the_first_row_goes_to_the_tabs() {
    let mut screens = chosen(3);
    press(&mut screens, &[Button::Menu, Down, Up]);
    assert!(!on_tabs(&screens));
    press(&mut screens, &[Up, Up]);
    assert!(on_tabs(&screens));
    // There they change the category, and not a value.
    assert_eq!(press(&mut screens, &[Right]), None);
    assert_eq!((rows(&screens).0, on_tabs(&screens)), (Label::Games, true));
    assert_eq!(press(&mut screens, &[Left, Left]), None);
    assert_eq!(rows(&screens).0, Label::System);
    press(&mut screens, &[R]);
    assert_eq!(
        (rows(&screens).0, on_tabs(&screens)),
        (Label::Display, true)
    );
    for enter in [Down, A] {
        let mut screens = screens.clone();
        assert_eq!(press(&mut screens, &[enter]), None);
        assert_eq!((rows(&screens).2, on_tabs(&screens)), (0, false));
    }
    press(&mut screens, &[B]);
    assert_eq!(screens.view(), View::Home);
}

#[test]
fn down_stays_in_the_category() {
    let mut screens = chosen(3);
    press(&mut screens, &[Button::Menu]);
    press(&mut screens, &[Down; 30]);
    assert_eq!((rows(&screens).0, rows(&screens).2), (Label::Display, 1));
    press(&mut screens, &[L]);
    press(&mut screens, &[Down; 30]);
    assert_eq!((rows(&screens).0, rows(&screens).2), (Label::System, 2));
}

#[test]
fn the_tabs_leave_the_displays() {
    let mut screens = chosen(3);
    press(&mut screens, &[Button::Menu, A, R]);
    assert_eq!((rows(&screens).0, rows(&screens).2), (Label::Games, 0));
    press(&mut screens, &[L, A, L]);
    assert_eq!(rows(&screens).0, Label::System);
}

#[test]
fn values_wrap_and_are_told() {
    let mut screens = chosen(1);
    let to_delay = [Button::Menu, Down];
    press(&mut screens, &to_delay);
    let set = |value| Some(FromUi::Set(Row::Delay, value));
    assert_eq!(press(&mut screens, &[Right]), set(2));
    assert_eq!(screens.settings().delay_seconds, 10);
    assert_eq!(press(&mut screens, &[A]), set(0));
    assert_eq!(press(&mut screens, &[Left]), set(2));
    assert_eq!(rows(&screens).1[1].value, Value::Label(Label::TenSeconds));
}

#[test]
fn b_returns_to_the_row_it_came_from() {
    let mut screens = chosen(3);
    press(&mut screens, &[Button::Menu, A]);
    assert!(rows(&screens).1.is_empty());
    assert_eq!(press(&mut screens, &[Down, A]), None);
    press(&mut screens, &[B]);
    assert_eq!((rows(&screens).0, rows(&screens).2), (Label::Display, 0));
    // Left opens nothing.
    press(&mut screens, &[R, Down, Left]);
    assert_eq!(rows(&screens).2, 1);
    press(&mut screens, &[Right]);
    assert_eq!(grid(&screens).1, 3);
    press(&mut screens, &[B]);
    assert_eq!((rows(&screens).0, rows(&screens).2), (Label::Games, 1));
}

/// Two known displays, `desk` and `tv`, with only the second one connected. It has HDR if `hdr`
/// tells how it is, and the list is open.
fn displays(hdr: Option<bool>) -> Screens {
    let mut screens = chosen(1);
    let known = |id: &str| Known {
        id: id.into(),
        name: id.to_uppercase(),
        auto: false,
        picture: Picture::default(),
    };
    screens.receive(ToUi::Settings(Box::new(Settings {
        is_set_up: true,
        displays: vec![known("desk"), known("tv")],
        ..Settings::default()
    })));
    let mode = |width, height, hz| Mode { width, height, hz };
    screens.receive(ToUi::Connected(vec![Abilities {
        id: "tv".into(),
        modes: vec![
            mode(3840, 2160, 60),
            mode(3840, 2160, 30),
            mode(1920, 1080, 120),
            mode(1920, 1080, 60),
        ],
        native: (3840, 2160),
        own: mode(3840, 2160, 30),
        now: mode(3840, 2160, 60),
        hdr,
    }]));
    press(&mut screens, &[Button::Menu, A]);
    screens
}

/// The title and the note of the settings.
#[track_caller]
fn around(screens: &Screens) -> (Option<Title>, Option<Label>) {
    match screens.view() {
        View::Settings { title, note, .. } => (title, note),
        other => panic!("{other:?} is not the settings"),
    }
}

fn values(screens: &Screens) -> Vec<Value> {
    rows(screens).1.into_iter().map(|line| line.value).collect()
}

#[test]
fn each_display_has_its_page() {
    let mut screens = displays(Some(true));
    let (_, lines, focused) = rows(&screens);
    assert_eq!((lines.len(), lines[0].note, focused), (2, None, 0));
    assert_eq!(lines[1].note, Some(Label::ConnectedNow));
    assert_eq!(lines[1].value, Value::Display { opens_here: false });
    assert_eq!(
        around(&screens),
        (Some(Title::Displays), Some(Label::NewDisplays))
    );
    // Left opens nothing, and there are only two.
    assert_eq!(press(&mut screens, &[Down, Down, Left]), None);
    assert_eq!(rows(&screens).2, 1);
    press(&mut screens, &[A]);
    let title = Title::Display {
        name: "TV".into(),
        now: Mode {
            width: 3840,
            height: 2160,
            hz: 60,
        },
        has_hdr_on: true,
    };
    assert_eq!(around(&screens), (Some(title), Some(Label::OnlyWhileOpen)));
    let automatic = [
        // It does not open by itself there, so nothing changes.
        Value::AutomaticSize(3840, 2160),
        Value::AutomaticRate(30),
        Value::Label(Label::Automatic),
        Value::Label(Label::Off),
    ];
    assert_eq!(values(&screens), automatic);
    let auto = |is_on| Some(FromUi::Auto("tv".into(), is_on));
    assert_eq!(
        press(&mut screens, &[Down, Down, Down, Down, A]),
        auto(true)
    );
    assert_eq!(values(&screens)[1], Value::AutomaticRate(60));
    assert_eq!(values(&screens)[2], Value::AutomaticHdr);
    assert_eq!(press(&mut screens, &[Left]), auto(false));
    press(&mut screens, &[B]);
    assert_eq!(rows(&screens).2, 1);
    press(&mut screens, &[B]);
    assert_eq!((rows(&screens).0, rows(&screens).2), (Label::Display, 0));
}

#[test]
fn a_picture_is_chosen_first_and_then_applied() {
    let mut screens = displays(Some(false));
    press(&mut screens, &[Down, A]);
    // Nothing to apply yet.
    assert_eq!(press(&mut screens, &[A]), None);
    assert_eq!(press(&mut screens, &[Left]), None);
    assert_eq!(values(&screens)[0], Value::Size(1920, 1080));
    assert_eq!(around(&screens).1, Some(Label::PressToApply));
    // The highest rate at that resolution, and then one of its own.
    assert_eq!(values(&screens)[1], Value::AutomaticRate(120));
    press(&mut screens, &[Down, Right, Right]);
    assert_eq!(values(&screens)[1], Value::Rate(60));
    press(&mut screens, &[Down, Right]);
    assert_eq!(values(&screens)[2], Value::Label(Label::On));
    let picture = Picture {
        size: Some((1920, 1080)),
        hz: Some(60),
        hdr: Some(true),
    };
    let apply = Some(FromUi::Picture("tv".into(), picture));
    assert_eq!(press(&mut screens.clone(), &[A]), apply);
    // Without it, everything is as before.
    press(&mut screens, &[B, A]);
    assert_eq!(values(&screens)[0], Value::AutomaticSize(3840, 2160));
    assert_eq!(around(&screens).1, Some(Label::OnlyWhileOpen));
}

#[test]
fn a_picture_waits_for_the_end_of_a_game() {
    let mut screens = displays(Some(false));
    press(&mut screens, &[Down, A, Left]);
    assert_eq!(around(&screens).1, Some(Label::PressToApply));
    screens.status = Status::Running("0".into());
    assert_eq!(around(&screens).1, Some(Label::CloseGameToChoose));
    assert_eq!(press(&mut screens, &[A]), None);
    press(&mut screens, &[Left]);
    assert_eq!(values(&screens)[0], Value::Size(1920, 1080));
    // The rest of the page works.
    let auto = Some(FromUi::Auto("tv".into(), true));
    assert_eq!(press(&mut screens, &[Down, Down, Down, A]), auto);
}

#[test]
fn a_rate_that_the_new_resolution_does_not_have_is_automatic_again() {
    let mut screens = displays(None);
    press(&mut screens, &[Down, A, Down, Right, Right]);
    assert_eq!(values(&screens)[1], Value::Rate(30));
    press(&mut screens, &[Up, Left]);
    assert_eq!(values(&screens)[1], Value::AutomaticRate(120));
    // The values wrap.
    press(&mut screens, &[Right]);
    assert_eq!(values(&screens)[0], Value::AutomaticSize(3840, 2160));
    // Without HDR, there is nothing to choose.
    assert_eq!(values(&screens)[2], Value::Fixed(Label::NoHdr));
    press(&mut screens, &[Down, Down, Right]);
    assert_eq!(around(&screens).1, Some(Label::OnlyWhileOpen));
}

#[test]
fn a_display_that_is_not_there_only_has_the_automatic_start() {
    let mut screens = displays(None);
    press(&mut screens, &[A]);
    assert_eq!(values(&screens), [Value::Label(Label::Off)]);
    assert_eq!(around(&screens).1, Some(Label::ConnectToChoose));
    let auto = Some(FromUi::Auto("desk".into(), true));
    assert_eq!(press(&mut screens, &[A]), auto);
    // One that a program streams is there, without modes.
    let mut screens = displays(None);
    press(&mut screens, &[Down, A, Down, Down, Down]);
    screens.receive(ToUi::Connected(vec![Abilities {
        id: "tv".into(),
        ..Abilities::default()
    }]));
    assert_eq!((values(&screens).len(), rows(&screens).2), (1, 0));
    assert_eq!(around(&screens).1, Some(Label::StreamedPicture));
}

#[test]
fn the_new_picture_asks_and_goes_back_by_itself() {
    let mut screens = displays(None);
    press(&mut screens, &[Down, A, Left, A]);
    screens.receive(ToUi::Trial(10));
    let options = vec![Text::Undo, Text::Keep];
    assert_eq!(menu(&screens), (Text::KeepPicture, options, 0));
    press(&mut screens, &[Down]);
    screens.receive(ToUi::Trial(9));
    match screens.view() {
        View::Menu { body, focused, .. } => {
            assert_eq!((body, focused), (Some(Text::GoesBackIn(9)), 1));
        }
        other => panic!("{other:?} is not the question"),
    }
    let answer = |is_good| Some(FromUi::KeepPicture(is_good));
    assert_eq!(press(&mut screens.clone(), &[A]), answer(true));
    assert_eq!(press(&mut screens.clone(), &[Up, A]), answer(false));
    // The Xbox button is no answer, and the tray waits for one.
    let mut asked = screens.clone();
    assert_eq!(asked.call(), None);
    asked.receive(ToUi::GoTo(Section::ChooseGames));
    assert_eq!(asked.view(), screens.view());
    assert_eq!(press(&mut screens.clone(), &[B]), answer(false));
    // Nobody answers.
    screens.receive(ToUi::Trial(0));
    assert_eq!(values(&screens)[0], Value::AutomaticSize(3840, 2160));
    assert_eq!(rows(&screens).2, 0);
}

#[test]
fn a_picture_that_was_refused_says_so_until_the_next_button() {
    let mut screens = displays(None);
    press(&mut screens, &[Down, A, Left, A]);
    screens.receive(ToUi::PictureRefused);
    assert_eq!(values(&screens)[0], Value::AutomaticSize(3840, 2160));
    assert_eq!(around(&screens).1, Some(Label::PictureRefused));
    press(&mut screens, &[Down]);
    assert_eq!(around(&screens).1, Some(Label::OnlyWhileOpen));
}

/// The grid with `count` found, opened from the settings.
fn choosing(count: usize) -> Screens {
    let mut screens = chosen(count);
    press(&mut screens, &[Button::Menu, R, Down, A]);
    screens
}

#[test]
fn the_grid_moves_like_the_prototype() {
    let mut screens = choosing(10);
    let mut at = |buttons: &[Button]| {
        press(&mut screens, buttons);
        grid(&screens).2
    };
    assert_eq!(at(&[Up, Left]), 0);
    assert_eq!(at(&[Right, Down]), 8);
    // From a full row to the last cover of a shorter one.
    assert_eq!(at(&[Up, Right, Right, Right, Right, Down]), 9);
    assert_eq!(at(&[Down, Right]), 9);
    assert_eq!(at(&[Up]), 2);
    // From the end of a row to the next one.
    assert_eq!(at(&[Right, Right, Right, Right, Right]), 7);
}

#[test]
fn a_toggle_changes_the_count_at_once() {
    let mut screens = choosing(3);
    assert_eq!(grid(&screens).3, Tally::Shown(1));
    let show = |id: &str, is_shown| Some(FromUi::Show(id.into(), is_shown));
    assert_eq!(press(&mut screens, &[Right, A]), show("1", true));
    assert_eq!(grid(&screens).3, Tally::Shown(2));
    assert_eq!(press(&mut screens, &[A]), show("1", false));
}

#[test]
fn the_tabs_go_around() {
    let mut screens = chosen(0);
    screens.receive(ToUi::Found(vec![found("a", true), found("pc", false)]));
    press(&mut screens, &[Button::Menu, R, Down, A]);
    let show = |id: &str, is_shown| Some(FromUi::Show(id.into(), is_shown));
    for (button, tab, count) in [(R, 1, 1), (R, 2, 1), (R, 0, 2), (L, 2, 1)] {
        press(&mut screens, &[button]);
        assert_eq!(grid(&screens), (tab, count, 0, Tally::Shown(1)));
    }
    assert_eq!(press(&mut screens, &[A]), show("pc", true));
}

#[test]
fn a_new_find_comes_first_and_keeps_the_focus() {
    let mut screens = choosing(2);
    press(&mut screens, &[Right]);
    let new = Found {
        is_new: true,
        ..found("new", false)
    };
    screens.receive(ToUi::Found(vec![found("0", true), found("1", false), new]));
    let View::Choose {
        listed, focused, ..
    } = screens.view()
    else {
        unreachable!()
    };
    assert_eq!((listed, focused), (vec![2, 0, 1], 2));
}

#[test]
fn a_search_can_be_cancelled() {
    let mut screens = choosing(2);
    assert_eq!(press(&mut screens, &[Y]), Some(FromUi::Search));
    assert_eq!(screens.view(), View::Searching);
    let mut cancelled = screens.clone();
    press(&mut cancelled, &[A, B]);
    cancelled.receive(ToUi::Searched(2));
    assert_eq!(grid(&cancelled).3, Tally::Shown(1));
    screens.receive(ToUi::Searched(0));
    assert_eq!(grid(&screens).3, Tally::New(0));
    press(&mut screens, &[Right]);
    assert_eq!(grid(&screens).3, Tally::Shown(1));
}

#[test]
fn first_use_opens_choose_games_once() {
    let start = || {
        let mut screens = with(&["0"]);
        screens.receive(ToUi::Found(vec![found("0", true)]));
        assert_eq!(screens.view(), View::Home);
        screens.receive(ToUi::Settings(Box::default()));
        assert_eq!(grid(&screens).2, 0);
        screens
    };
    let mut screens = start();
    assert_eq!(press(&mut screens, &[B]), Some(FromUi::SetUp));
    assert_eq!(screens.view(), View::Home);
    screens.receive(ToUi::Found(vec![found("0", true)]));
    assert_eq!(screens.view(), View::Home);
    // Also through the other screens, and with the Xbox button.
    let mut screens = start();
    press(&mut screens, &[X, B]);
    assert_eq!(press(&mut screens, &[B]), Some(FromUi::SetUp));
    let mut screens = start();
    press(&mut screens, &[Y]);
    assert_eq!(screens.call(), Some(FromUi::SetUp));
    assert_eq!(screens.view(), View::Home);
}

fn entry(path: &str, kind: Kind) -> Entry {
    let path = PathBuf::from(path);
    let name = path.file_name().unwrap_or(path.as_os_str());
    Entry {
        name: name.to_string_lossy().into_owned(),
        path,
        kind,
    }
}

fn folder(path: Option<&str>, entries: Vec<Entry>) -> ToUi {
    ToUi::Folder {
        path: path.map(PathBuf::from),
        entries,
    }
}

#[test]
fn add_game_goes_down_and_up() {
    let mut screens = choosing(1);
    assert_eq!(press(&mut screens, &[X]), Some(FromUi::Browse(None)));
    let drives = || {
        let drives = [r"C:\", r"D:\"].map(|drive| entry(drive, Kind::Folder));
        folder(None, drives.into())
    };
    screens.receive(drives());
    let games = Some(FromUi::Browse(Some(r"D:\".into())));
    assert_eq!(press(&mut screens, &[Down, Down, A]), games);
    // The answer about a folder that was left is not for this one.
    screens.receive(drives());
    let is_empty = |screens: &Screens| match screens.view() {
        View::Add { items, .. } => items == [Item::Previous],
        _ => false,
    };
    assert!(is_empty(&screens));
    // A folder that cannot be read only has the way back.
    screens.receive(folder(Some(r"D:\"), Vec::new()));
    assert!(is_empty(&screens));
    let program = entry(r"D:\game.exe", Kind::Game);
    let look = Some(FromUi::Look(program.path.clone()));
    let asked = screens.receive(folder(Some(r"D:\"), vec![program.clone()]));
    assert_eq!(asked, look);
    assert_eq!(press(&mut screens, &[A]), Some(FromUi::Add(program.path)));
    // Back to the drives, on the one that was left, and then to the grid.
    assert_eq!(press(&mut screens, &[B]), Some(FromUi::Browse(None)));
    screens.receive(drives());
    let View::Add { focused, .. } = screens.view() else {
        unreachable!()
    };
    assert_eq!(focused, 1);
    assert_eq!(press(&mut screens, &[B]), None);
    assert_eq!(grid(&screens).1, 1);
}

#[test]
fn an_uninstaller_cannot_be_added() {
    let mut screens = choosing(1);
    press(&mut screens, &[X]);
    let entries = vec![entry(r"C:\unins000.exe", Kind::Uninstaller)];
    assert_eq!(screens.receive(folder(None, entries)), None);
    assert_eq!(press(&mut screens, &[A]), None);
}

#[test]
fn what_was_added_can_be_played() {
    let mut screens = choosing(1);
    press(&mut screens, &[X]);
    screens.receive(ToUi::Games(vec![card("0"), card("new")]));
    screens.receive(ToUi::Found(vec![found("0", true), found("new", true)]));
    let path = PathBuf::from(r"D:\new.exe");
    screens.receive(folder(None, vec![entry(r"D:\new.exe", Kind::Game)]));
    press(&mut screens, &[A]);
    let added = |id: &str| ToUi::Added {
        path: path.clone(),
        card: card(id),
    };
    screens.receive(added("new"));
    let seen = |is_searched| {
        let card = card("new");
        View::Added(Box::new(Seen { card, is_searched }))
    };
    assert_eq!(screens.view(), seen(false));
    // Even without images, the search is over.
    screens.receive(ToUi::Art {
        id: "new".into(),
        art: Art::default(),
    });
    assert_eq!(screens.view(), seen(true));
    let mut back = screens.clone();
    press(&mut back, &[B]);
    assert_eq!(grid(&back).2, 1);
    let play = Some(FromUi::Play("new".into()));
    assert_eq!(press(&mut screens, &[A]), play);
    assert_eq!(screens.view(), View::Opening(1));
}

#[test]
fn a_late_answer_does_not_take_the_screen() {
    let mut screens = choosing(1);
    press(&mut screens, &[X]);
    screens.receive(folder(None, vec![entry(r"D:\new.exe", Kind::Game)]));
    assert!(press(&mut screens, &[A]).is_some());
    // It is on its way already.
    assert_eq!(press(&mut screens, &[A]), None);
    // The user went up and came back to other folders.
    press(&mut screens, &[B, X]);
    screens.receive(ToUi::Added {
        path: r"D:\new.exe".into(),
        card: card("new"),
    });
    assert!(matches!(screens.view(), View::Add { .. }));
}

#[test]
fn play_now_never_opens_another_game() {
    let mut screens = choosing(1);
    press(&mut screens, &[X]);
    screens.receive(folder(None, vec![entry(r"D:\new.exe", Kind::Game)]));
    press(&mut screens, &[A]);
    screens.receive(ToUi::Added {
        path: r"D:\new.exe".into(),
        card: card("new"),
    });
    assert_eq!(press(&mut screens, &[A]), None);
    assert!(matches!(screens.view(), View::Choose { .. }));
}

#[test]
fn hiding_a_game_leaves_the_row() {
    let mut screens = with(&["a", "b"]);
    screens.receive(ToUi::Found(vec![found("a", true), found("b", true)]));
    press(&mut screens, &[Right, X]);
    let options = vec![Text::HideGame, Text::Cancel];
    assert_eq!(menu(&screens), (Text::Name("B".into()), options, 0));
    let mut kept = screens.clone();
    press(&mut kept, &[Down, A]);
    assert_eq!(kept.games().len(), 2);
    let hide = |id: &str| Some(FromUi::Show(id.into(), false));
    assert_eq!(press(&mut screens, &[A]), hide("b"));
    assert_eq!((screens.games().len(), screens.selected()), (1, 0));
    assert!(!screens.found()[1].is_shown);
    // The one that runs stays until it ends.
    screens.receive(running("a"));
    assert_eq!(press(&mut screens, &[X, A]), hide("a"));
    assert_eq!(screens.games().len(), 1);
}

#[test]
fn the_card_of_the_controller() {
    let mut screens = with(&["a"]);
    for close in [A, B, Button::View] {
        press(&mut screens, &[Button::View, Left]);
        assert_eq!(screens.view(), View::Pads);
        press(&mut screens, &[close]);
        assert_eq!(screens.view(), View::Home);
    }
}

#[test]
fn the_call_leaves_every_screen() {
    let to_grid = [Button::Menu, R, Down, A];
    let with_last = |last: &[Button]| [&to_grid[..], last].concat();
    let ways = [
        vec![Button::Menu],
        vec![Button::Menu, A],
        vec![Button::View],
        vec![X],
        with_last(&[]),
        with_last(&[X]),
        with_last(&[Y]),
    ];
    for way in ways {
        let mut screens = chosen(2);
        press(&mut screens, &way);
        assert_ne!(screens.view(), View::Home, "{way:?}");
        assert_eq!(screens.call(), None);
        assert_eq!(screens.view(), View::Home, "{way:?}");
    }
}

#[test]
fn a_game_that_starts_leaves_the_settings() {
    let mut screens = chosen(2);
    press(&mut screens, &[A, B, Button::Menu]);
    assert_eq!(rows(&screens).2, 0);
    screens.receive(running("0"));
    assert_eq!(screens.view(), View::Home);
    // It is said again each time the launcher comes, and the settings stay.
    press(&mut screens, &[Button::Menu]);
    screens.receive(running("0"));
    assert_eq!(rows(&screens).2, 0);
}

#[test]
fn tells_of_lost_settings_until_the_user_acts() {
    let mut screens = with(&["a", "b"]);
    assert!(!screens.lost_settings());
    screens.receive(ToUi::SettingsLost);
    press(&mut screens, &[Right, Down]);
    assert!(screens.lost_settings());
    press(&mut screens, &[A]);
    assert!(!screens.lost_settings());
}

#[test]
fn a_section_opens_from_anywhere_but_a_game_that_closes() {
    let mut screens = chosen(3);
    for buttons in [&[][..], &[B], &[Button::Menu, R, A], &[ViewButton]] {
        press(&mut screens, buttons);
        screens.receive(ToUi::GoTo(Section::Settings));
        assert_eq!((rows(&screens).0, rows(&screens).2), (Label::Display, 0));
        screens.receive(ToUi::GoTo(Section::ChooseGames));
        assert_eq!(grid(&screens).1, 3);
        // B goes back through the settings, as from there.
        press(&mut screens, &[B]);
        assert_eq!(rows(&screens).0, Label::Games);
        press(&mut screens, &[B]);
        assert_eq!(screens.view(), View::Home);
    }
    screens.receive(running("0"));
    screens.receive(ToUi::GoTo(Section::Settings));
    assert_eq!(rows(&screens).0, Label::Display);
    // These are about what is happening to the game, and must be answered first.
    let closing = Status::Closing("0".into());
    let stuck = Status::Stuck("0".into(), Stuck::Frozen);
    for status in [closing, stuck] {
        screens.receive(ToUi::Status(status));
        let before = screens.view();
        screens.receive(ToUi::GoTo(Section::Settings));
        assert_eq!(screens.view(), before);
    }
}

#[test]
fn a_section_answers_the_first_use() {
    let mut screens = with(&["0"]);
    screens.receive(ToUi::Settings(Box::default()));
    screens.receive(ToUi::Found(vec![found("0", true), found("1", false)]));
    assert_eq!(grid(&screens).1, 2);
    let mut other = screens.clone();
    // Done there is the end of the first use, as if it had opened by itself.
    assert_eq!(screens.receive(ToUi::GoTo(Section::ChooseGames)), None);
    assert_eq!(press(&mut screens, &[B]), Some(FromUi::SetUp));
    assert_eq!(screens.view(), View::Home);
    // Whoever goes to the settings knows the way, so it does not come later over another screen.
    let answer = other.receive(ToUi::GoTo(Section::Settings));
    assert_eq!(answer, Some(FromUi::SetUp));
    assert_eq!(rows(&other).0, Label::Display);
    press(&mut other, &[B]);
    other.receive(ToUi::Found(vec![found("0", true)]));
    assert_eq!(other.view(), View::Home);
}

#[test]
fn a_section_opens_after_a_game_that_cannot_be_closed() {
    let mut screens = chosen(1);
    screens.receive(running("0"));
    screens.receive(ToUi::Status(Status::Stuck("0".into(), Stuck::Denied)));
    press(&mut screens, &[B]);
    assert_eq!(screens.view(), View::Home);
    screens.receive(ToUi::GoTo(Section::Settings));
    assert_eq!(rows(&screens).0, Label::Display);
}

#[test]
fn the_battery_warning_is_only_for_those_that_tell_their_battery() {
    let pad = |battery| {
        vec![Pad {
            battery,
            ..Pad::default()
        }]
    };
    let labels = |screens: &Screens| {
        let lines = rows(screens).1;
        lines
            .iter()
            .filter_map(|line| line.label)
            .collect::<Vec<_>>()
    };
    let both = [Label::ButtonIcons, Label::BatteryWarning];
    let mut screens = chosen(1);
    screens.receive(ToUi::Pads(pad(Battery::Unknown)));
    press(&mut screens, &[Button::Menu, R, R]);
    assert_eq!(labels(&screens), both[..1]);
    // There is nothing below to go to.
    press(&mut screens, &[Down]);
    assert_eq!((rows(&screens).0, rows(&screens).2), (Label::Controller, 0));
    screens.receive(ToUi::Pads(pad(Battery::Level(2))));
    assert_eq!(labels(&screens), both);
    press(&mut screens, &[Down]);
    assert_eq!(rows(&screens).2, 1);
    // It leaves with the controller, and A is then for the row that has the focus.
    screens.receive(ToUi::Pads(Vec::new()));
    assert_eq!(
        (labels(&screens), rows(&screens).2),
        (both[..1].to_vec(), 0)
    );
    let answer = press(&mut screens, &[A]);
    assert_eq!(answer, Some(FromUi::Set(Row::ButtonIcons, 1)));
}
