//! Joins the screens, the images and the window.

use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

use slint::wgpu_30::wgpu;
use slint::{ComponentHandle, Image, SharedString, Timer, TimerMode};
use tv_core::carousel::layout;
use tv_core::game::{Button, FromUi, Status, ToUi};
use tv_core::navigation::Navigation;
use tv_core::texts::{Language, played, text};
use tv_core::transition::{Curve, Transition};
use tv_ui::images::{Face, Opened, Request};
use tv_ui::renderer::{CarouselRenderer, needs_renderer};
use tv_ui::screen::{Screens, View};
use tv_ui::system;

use self::draw::{Grid, Scroll};
use crate::bench::Bench;
use crate::{MainWindow, Screen};

mod draw;

/// Time without a press before the warning about the battery leaves.
const REST: Duration = Duration::from_secs(3);

/// The values that change smoothly, besides the row of covers.
struct Motion {
    /// From the first background to the second one.
    background: Transition,
    tone: [Transition; 3],
    home: Transition,
    hints: Transition,
    /// The art of the game that opens.
    art: Transition,
    /// The grid, the size of its focus and its first row.
    choose: Transition,
    grown: Transition,
    top_row: Transition,
}

impl Motion {
    fn new() -> Self {
        let fade = |value, ms| Transition::new(value, Duration::from_millis(ms), Curve::Ease);
        Self {
            background: fade(0.0, 450),
            tone: [0.0; 3].map(|value| fade(value, 450)),
            home: fade(1.0, 300),
            hints: fade(0.0, 400),
            art: Transition::new(0.0, Duration::from_millis(700), Curve::Smooth),
            choose: fade(0.0, 300),
            grown: Transition::new(1.0, Duration::from_millis(360), Curve::Smooth),
            top_row: Transition::new(0.0, Duration::from_millis(360), Curve::Smooth),
        }
    }

    fn show(&self, window: &MainWindow, now: Duration) {
        let [red, green, blue] = self.tone.each_ref().map(|channel| channel.at(now) as u8);
        window.set_tone(slint::Color::from_rgb_u8(red, green, blue));
        window.set_background_mix(self.background.at(now));
        window.set_home_presence(self.home.at(now));
        window.set_hints_presence(self.hints.at(now));
        window.set_art_grown(self.art.at(now));
        window.set_choose_presence(self.choose.at(now));
        window.set_cover_grown(self.grown.at(now));
        window.set_top_row(self.top_row.at(now));
    }

    fn is_moving(&self, now: Duration) -> bool {
        let single = [
            &self.background,
            &self.home,
            &self.hints,
            &self.art,
            &self.choose,
            &self.grown,
            &self.top_row,
        ];
        let mut all = single.into_iter().chain(&self.tone);
        all.any(|value| value.is_moving(now))
    }

    /// Ends every movement at once, for who does not want animations.
    fn settle(&mut self) {
        let single = [
            &mut self.background,
            &mut self.home,
            &mut self.hints,
            &mut self.art,
            &mut self.choose,
            &mut self.grown,
            &mut self.top_row,
        ];
        let all = single.into_iter().chain(&mut self.tone);
        all.for_each(Transition::settle);
    }
}

pub struct App {
    window: slint::Weak<MainWindow>,
    /// That of Windows, for when the user did not choose another.
    system_language: Language,
    start: Instant,
    screens: Screens,
    navigation: Navigation,
    images: Sender<Request>,
    renderer: Option<CarouselRenderer>,
    /// Size of the drawing, when it is not that of the window.
    size: Option<(u32, u32)>,
    /// The last position of the row that was drawn, or `None` if something changed since.
    drawn: Option<f32>,
    /// What the renderer has or will have for each game.
    covers: Vec<Option<Face>>,
    /// The game whose large images were asked for, and the number of that request.
    selected: Option<(String, Option<PathBuf>, Option<PathBuf>)>,
    ticket: u64,
    /// The large picture of the other screens, with the number of its request.
    picture: Option<Face>,
    picture_ticket: u64,
    grid: Grid,
    scroll: Scroll,
    motion: Motion,
    /// No button was pressed for a while.
    resting: bool,
    rest: Timer,
    pub bench: Option<Bench>,
}

impl App {
    pub fn new(
        window: slint::Weak<MainWindow>,
        language: Language,
        size: Option<(u32, u32)>,
        images: Sender<Request>,
    ) -> Self {
        Self {
            window,
            system_language: language,
            start: Instant::now(),
            screens: Screens::new(),
            navigation: Navigation::new(0),
            images,
            renderer: None,
            size,
            drawn: None,
            covers: Vec::new(),
            selected: None,
            ticket: 0,
            picture: None,
            picture_ticket: 0,
            grid: Grid::new(),
            scroll: Scroll::default(),
            motion: Motion::new(),
            resting: false,
            rest: Timer::default(),
            bench: None,
        }
    }

    fn language(&self) -> Language {
        let chosen = self.screens.settings().language;
        chosen.unwrap_or(self.system_language)
    }

    /// Adds to an answer that the card of the controllers opened or closed.
    fn answers(&self, answer: Option<FromUi>, before: bool) -> Vec<FromUi> {
        let now = self.shows_pads();
        let watch = (now != before).then_some(FromUi::Watch(now));
        answer.into_iter().chain(watch).collect()
    }

    fn shows_pads(&self) -> bool {
        self.screens.view() == View::Pads
    }

    /// Acts on a button and returns what to tell the agent.
    pub fn press(&mut self, button: Button) -> Vec<FromUi> {
        if self.screens.settings().sounds {
            system::tick();
        }
        let shows_pads = self.shows_pads();
        let answer = self.change(|screens| screens.press(button), Some(button));
        self.wait_for_rest();
        self.show();
        self.answers(answer, shows_pads)
    }

    /// The Xbox button, or Menu and View. Returns what to tell the agent.
    pub fn call(&mut self) -> Vec<FromUi> {
        let shows_pads = self.shows_pads();
        let answer = self.change(Screens::call, None);
        self.wait_for_rest();
        self.show();
        self.answers(answer, shows_pads)
    }

    /// Takes a message of the agent about what is on the screens, and returns what to tell it.
    pub fn receive(&mut self, message: ToUi) -> Vec<FromUi> {
        let shows_pads = self.shows_pads();
        match &message {
            // The files may be new even if their names are the same.
            ToUi::Art { id, .. } => {
                if let Some(index) = self.index(id) {
                    self.covers[index] = None;
                }
                self.selected.take_if(|(selected, ..)| selected == id);
                self.grid.forget(id);
                self.picture = None;
            }
            ToUi::Ended(_) => self.wait_for_rest(),
            // The first games: whoever just arrived has not seen the warning yet.
            ToUi::Games(_) if !self.resting && !self.rest.running() => self.wait_for_rest(),
            _ => {}
        }
        let answer = self.change(|screens| screens.receive(message), None);
        self.show();
        self.answers(answer, shows_pads)
    }

    /// Changes the screens, and keeps the row and its covers in step with the games. Only the
    /// button of a direction moves the row little by little.
    fn change<T>(&mut self, act: impl FnOnce(&mut Screens) -> T, button: Option<Button>) -> T {
        let old: Vec<String> = self.ids();
        let answer = act(&mut self.screens);
        let new = self.ids();
        if old != new {
            let from: Vec<Option<usize>> = new
                .iter()
                .map(|id| old.iter().position(|old| old == id))
                .collect();
            let cover = |index: &Option<usize>| self.covers.get((*index)?).cloned().flatten();
            self.covers = from.iter().map(cover).collect();
            if let Some(renderer) = &mut self.renderer {
                renderer.arrange(&from);
            }
            self.jump();
        } else if self.navigation.selected() != self.screens.selected() {
            match button {
                Some(Button::Left) => self.navigation.press(self.start.elapsed(), -1),
                Some(Button::Right) => self.navigation.press(self.start.elapsed(), 1),
                _ => self.jump(),
            }
        }
        answer
    }

    /// Takes an image that was asked for, unless something newer was asked for since.
    pub fn take_image(&mut self, image: Opened) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        match image {
            Opened::Cover { id, face, image } => {
                let Some(index) = self.index(&id) else { return };
                if let (Some(wanted), Some(renderer)) = (&self.covers[index], &mut self.renderer)
                    && *wanted == face
                {
                    renderer.set_cover(index, face.color, image.as_ref());
                    self.redraw();
                }
            }
            Opened::Thumb {
                id,
                face,
                image,
                faded,
            } => {
                self.grid.take(&id, &face, [image, faded]);
                window.window().request_redraw();
            }
            Opened::Picture { ticket, image } if ticket == self.picture_ticket => {
                window.set_picture(Image::from_rgba8(image));
            }
            Opened::Background { ticket, image } if ticket == self.ticket => {
                let image = image.map(Image::from_rgb8).unwrap_or_default();
                // The new one goes to the side that is on its way out.
                let next = 1.0 - self.motion.background.target();
                if next == 1.0 {
                    window.set_background_b(image);
                } else {
                    window.set_background_a(image);
                }
                self.motion.background.go(self.start.elapsed(), next);
                window.window().request_redraw();
            }
            Opened::Full { ticket, image } if ticket == self.ticket => {
                window.set_art(image.map(Image::from_rgb8).unwrap_or_default());
            }
            Opened::Background { .. } | Opened::Full { .. } | Opened::Picture { .. } => {}
        }
    }

    /// Updates the clock and the words that depend on the day.
    pub fn tick(&self) {
        if let Some(window) = self.window.upgrade() {
            window.set_clock(system::clock().into());
        }
        self.show_game();
    }

    /// Draws the row, if it changed, right before the window does.
    pub fn before_frame(&mut self, device: &wgpu::Device, queue: &wgpu::Queue) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        let screen = window.window().size();
        let size = self.size.unwrap_or((screen.width, screen.height));
        // The mode of the display may change while the launcher is open.
        if needs_renderer(self.renderer.as_ref().map(CarouselRenderer::size), size) {
            let (device, queue) = (device.clone(), queue.clone());
            self.renderer = Some(CarouselRenderer::new(device, queue, size.0, size.1));
            self.drawn = None;
            self.covers.fill(None);
            self.ask_for_covers();
            // The other pictures have the size of the screen too.
            self.grid.forget_all();
            self.picture = None;
        }
        if let Some(bench) = &mut self.bench {
            bench.before_frame();
        }
        let now = self.start.elapsed();
        let position = self.navigation.position(now);
        if self.drawn != Some(position)
            && let Some(renderer) = &mut self.renderer
        {
            let texture = renderer.render(&layout(self.screens.games().len(), position));
            match Image::try_from(texture) {
                Ok(image) => window.set_carousel(image),
                Err(error) => eprintln!("the carousel cannot be shown: {error}"),
            }
            self.drawn = Some(position);
        }
        self.motion.show(&window, now);
        if self.navigation.is_moving(now) || self.motion.is_moving(now) {
            window.window().request_redraw();
        }
    }

    pub fn after_frame(&mut self) {
        if let (Some(bench), Some(window)) = (&mut self.bench, self.window.upgrade()) {
            let now = self.start.elapsed();
            let moving = self.navigation.is_moving(now) || self.motion.is_moving(now);
            bench.after_frame(moving || window.window().has_active_animations());
        }
    }

    pub fn drop_renderer(&mut self) {
        self.renderer = None;
        self.drawn = None;
    }

    pub fn games(&self) -> usize {
        self.screens.games().len()
    }

    fn ids(&self) -> Vec<String> {
        let games = self.screens.games().iter();
        games.map(|game| game.id.clone()).collect()
    }

    fn index(&self, id: &str) -> Option<usize> {
        self.screens.games().iter().position(|game| game.id == id)
    }

    /// Goes to the selected game without moving the row.
    fn jump(&mut self) {
        self.navigation = Navigation::at(self.screens.games().len(), self.screens.selected());
        self.redraw();
    }

    fn redraw(&mut self) {
        self.drawn = None;
        if let Some(window) = self.window.upgrade() {
            window.window().request_redraw();
        }
    }

    fn wait_for_rest(&mut self) {
        self.resting = false;
        let window = self.window.clone();
        // It would be a frame during the part of the measurement without movement.
        if self.bench.is_none() {
            self.rest.start(TimerMode::SingleShot, REST, move || {
                if let Some(window) = window.upgrade() {
                    window.invoke_rest();
                }
            });
        }
    }

    /// No button was pressed for a while, so the user had time to read the warning.
    pub fn take_rest(&mut self) {
        self.resting = true;
        self.show();
    }

    /// Asks for the covers that changed. Games without one get a card of their color.
    fn ask_for_covers(&mut self) {
        let Some(renderer) = &mut self.renderer else {
            return;
        };
        let mut changed = false;
        for (index, game) in self.screens.games().iter().enumerate() {
            let face = Face::of(game);
            if self.covers[index].as_ref() == Some(&face) {
                continue;
            }
            if face.cover.is_none() {
                renderer.set_cover(index, face.color, None);
                changed = true;
            }
            if face.has_files() {
                let _ = self.images.send(Request::Cover {
                    id: game.id.clone(),
                    face: face.clone(),
                });
            }
            self.covers[index] = Some(face);
        }
        if changed {
            self.redraw();
        }
    }

    /// Asks for the large images of the selected game.
    fn ask_for_selected(&mut self, window: &MainWindow) {
        let game = self.screens.games().get(self.screens.selected());
        let wanted = game.map(|game| {
            let art = &game.art;
            (game.id.clone(), art.background.clone(), art.full.clone())
        });
        if wanted == self.selected {
            return;
        }
        let id = |game: &Option<(String, _, _)>| game.as_ref().map(|(id, ..)| id.clone());
        if id(&wanted) != id(&self.selected) {
            window.set_art(Image::default());
        }
        self.selected = wanted;
        self.ticket += 1;
        let (background, full) = match &self.selected {
            Some((_, background, full)) => (background.clone(), full.clone()),
            None => (None, None),
        };
        let ticket = self.ticket;
        let _ = self.images.send(Request::Selected {
            ticket,
            background,
            full,
        });
    }

    fn show(&mut self) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        self.ask_for_covers();
        self.ask_for_selected(&window);
        self.show_game();
        let screen = self.draw(&window);
        let now = self.start.elapsed();
        let game = self.screens.games().get(self.screens.selected());
        let hints = screen == Screen::Home && game.is_some();
        let on = |is_on: bool| f32::from(u8::from(is_on));
        let shows_games = matches!(screen, Screen::Home | Screen::Opening | Screen::Pads);
        self.motion.home.go(now, on(shows_games));
        self.motion.choose.go(now, on(screen == Screen::Choose));
        self.motion.hints.go(now, on(hints));
        if screen == Screen::Opening {
            self.motion.art.go(now, 1.0);
        } else {
            self.motion.art.jump(0.0);
        }
        let color = game.map_or([0; 3], |game| game.art.color);
        for (channel, value) in self.motion.tone.iter_mut().zip(color) {
            channel.go(now, f32::from(value));
        }
        if self.screens.settings().reduced {
            self.motion.settle();
            self.navigation.settle();
        }
        window.window().request_redraw();
        window.set_screen(screen);
        window.set_busy(matches!(
            self.screens.status(),
            Status::Opening(_) | Status::Closing(_)
        ));
    }

    /// Shows the name of the selected game and the line under it.
    fn show_game(&self) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        let Some(game) = self.screens.games().get(self.screens.selected()) else {
            window.set_name(SharedString::default());
            window.set_note(SharedString::default());
            return;
        };
        let note = match self.screens.note() {
            Some(note) => text(self.language(), &note),
            None => {
                let days = game.last_played.map(system::days_since);
                played(self.language(), game.minutes, days)
            }
        };
        window.set_name(game.name.as_str().into());
        window.set_note(note.into());
    }
}
#[cfg(test)]
mod tests {
    use std::sync::mpsc::channel;

    use tv_core::game::{Art, Card};
    use tv_core::settings::Settings;

    use super::*;

    fn card(id: usize) -> Card {
        Card {
            id: id.to_string(),
            name: id.to_string(),
            minutes: None,
            last_played: None,
            from_steam: true,
            icon: None,
            art: Art::default(),
        }
    }

    /// The row moves by itself, so it must always be on the game with the name.
    #[test]
    fn the_row_follows_a_game_that_is_hidden() {
        use Button::{A, Left, Right, X};
        let window = slint::Weak::default();
        let mut app = App::new(window, Language::English, None, channel().0);
        app.receive(ToUi::Settings(Box::new(Settings {
            sounds: false,
            ..Settings::default()
        })));
        app.receive(ToUi::Games((0..5).map(card).collect()));
        for button in [X, A, Left, Left, Right, Right, Right] {
            app.press(button);
            assert_eq!(app.navigation.selected(), app.screens.selected());
            assert_eq!(app.covers.len(), app.games());
        }
        assert_eq!(app.games(), 4);
    }
}
