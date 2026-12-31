//! Joins the screens, the images and the window.

use std::path::PathBuf;
use std::rc::Rc;
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

use slint::wgpu_30::wgpu;
use slint::{ComponentHandle, Image, ModelRc, SharedString, Timer, TimerMode, VecModel};
use tv_core::carousel::layout;
use tv_core::game::{Button, FromUi, Status, ToUi};
use tv_core::navigation::Navigation;
use tv_core::texts::{Language, Text, played, text};
use tv_core::transition::{Curve, Transition};
use tv_ui::images::{Opened, Request};
use tv_ui::renderer::{CarouselRenderer, needs_renderer};
use tv_ui::screen::{Screens, View};
use tv_ui::system;

use crate::bench::Bench;
use crate::{MainWindow, Screen};

/// Time without a press before the hints show.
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
        }
    }

    fn show(&self, window: &MainWindow, now: Duration) {
        let [red, green, blue] = self.tone.each_ref().map(|channel| channel.at(now) as u8);
        window.set_tone(slint::Color::from_rgb_u8(red, green, blue));
        window.set_background_mix(self.background.at(now));
        window.set_home_presence(self.home.at(now));
        window.set_hints_presence(self.hints.at(now));
        window.set_art_grown(self.art.at(now));
    }

    fn is_moving(&self, now: Duration) -> bool {
        [&self.background, &self.home, &self.hints, &self.art]
            .into_iter()
            .chain(&self.tone)
            .any(|value| value.is_moving(now))
    }
}

/// What a cover is made from.
type Cover = (Option<PathBuf>, [u8; 3]);

pub struct App {
    window: slint::Weak<MainWindow>,
    language: Language,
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
    covers: Vec<Option<Cover>>,
    /// The game whose large images were asked for, and the number of that request.
    selected: Option<(String, Option<PathBuf>, Option<PathBuf>)>,
    ticket: u64,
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
            language,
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
            motion: Motion::new(),
            resting: false,
            rest: Timer::default(),
            bench: None,
        }
    }

    /// Acts on a button and returns what to tell the agent.
    pub fn press(&mut self, button: Button) -> Option<FromUi> {
        let answer = self.screens.press(button);
        let selected = self.screens.selected();
        if selected != self.navigation.selected() {
            match button {
                Button::Left => self.navigation.press(self.start.elapsed(), -1),
                Button::Right => self.navigation.press(self.start.elapsed(), 1),
                _ => self.jump(),
            }
        }
        self.wait_for_rest();
        self.show();
        answer
    }

    /// The Xbox button, or Menu and View. Returns what to tell the agent.
    pub fn call(&mut self) -> Option<FromUi> {
        let answer = self.screens.call();
        if self.navigation.selected() != self.screens.selected() {
            self.jump();
        }
        self.wait_for_rest();
        self.show();
        answer
    }

    /// Takes a message of the agent about the games or the controller.
    pub fn receive(&mut self, message: ToUi) {
        match &message {
            ToUi::Controller(connected) => {
                if let Some(window) = self.window.upgrade() {
                    window.set_controller(*connected);
                }
                return;
            }
            // The files may be new even if their names are the same.
            ToUi::Art { id, .. } => {
                if let Some(index) = self.index(id) {
                    self.covers[index] = None;
                }
                self.selected.take_if(|(selected, ..)| selected == id);
            }
            ToUi::Ended(_) => self.wait_for_rest(),
            // The first games: whoever just arrived needs the hints the most.
            ToUi::Games(_) if !self.resting && !self.rest.running() => self.wait_for_rest(),
            _ => {}
        }
        let old: Vec<String> = self.ids();
        self.screens.receive(message);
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
            self.jump();
        }
        self.show();
    }

    /// Takes an image that was asked for, unless something newer was asked for since.
    pub fn take_image(&mut self, image: Opened) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        match image {
            Opened::Cover { id, file, image } => {
                let Some(index) = self.index(&id) else { return };
                if let (Some((Some(wanted), color)), Some(renderer)) =
                    (&self.covers[index], &mut self.renderer)
                    && *wanted == file
                {
                    renderer.set_cover(index, *color, image.as_ref());
                    self.redraw();
                }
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
            Opened::Background { .. } | Opened::Full { .. } => {}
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
        // The hints would be frames during the part of the measurement without movement.
        if self.bench.is_none() {
            self.rest.start(TimerMode::SingleShot, REST, move || {
                if let Some(window) = window.upgrade() {
                    window.invoke_rest();
                }
            });
        }
    }

    /// No button was pressed for a while, so the hints can show.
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
            let cover = (game.art.cover.clone(), game.art.color);
            if self.covers[index].as_ref() == Some(&cover) {
                continue;
            }
            match cover.0.clone() {
                Some(file) => {
                    let id = game.id.clone();
                    let _ = self.images.send(Request::Cover { id, file });
                }
                None => {
                    renderer.set_cover(index, cover.1, None);
                    changed = true;
                }
            }
            self.covers[index] = Some(cover);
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
        let say = |what: &Text| SharedString::from(text(self.language, what));
        let screen = match self.screens.view() {
            View::Home => Screen::Home,
            View::Opening(_) => {
                window.set_opening_note(SharedString::default());
                Screen::Opening
            }
            View::Closing(_) => {
                window.set_opening_note(say(&Text::ClosingGame));
                self.motion.art.jump(1.0);
                Screen::Opening
            }
            View::Menu {
                title,
                body,
                options,
                focused,
            } => {
                window.set_menu_title(say(&title));
                window.set_menu_body(body.as_ref().map(say).unwrap_or_default());
                let options: Vec<SharedString> = options.iter().map(say).collect();
                window.set_menu_options(ModelRc::from(Rc::new(VecModel::from(options))));
                window.set_menu_focused(focused as i32);
                Screen::Menu
            }
        };
        let now = self.start.elapsed();
        let game = self.screens.games().get(self.screens.selected());
        let hints = screen == Screen::Home && self.resting && game.is_some();
        let on = |is_on: bool| f32::from(u8::from(is_on));
        self.motion.home.go(now, on(screen != Screen::Menu));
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
        window.window().request_redraw();
        window.set_screen(screen);
        window.set_busy(matches!(
            self.screens.status(),
            Status::Opening(_) | Status::Closing(_)
        ));
        window.set_hint_play(say(&self.screens.hint()));
        window.set_hint_exit(say(&Text::PowerOrExit));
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
            Some(note) => text(self.language, &note),
            None => {
                let days = game.last_played.map(system::days_since);
                played(self.language, game.minutes, days)
            }
        };
        window.set_name(game.name.as_str().into());
        window.set_note(note.into());
    }
}
