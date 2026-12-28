//! Measures the interface by itself, with invented games and presses.

use std::error::Error;
use std::fmt::Write as _;
use std::path::PathBuf;
use std::thread;
use std::time::{Duration, Instant};

use image::RgbaImage;
use image::imageops::{self, FilterType};
use tv_core::frame_stats::FrameStats;
use tv_core::game::{Art, Button, Card, ToUi};
use tv_ui::test_covers;

/// Longest time of a frame at 60 Hz, in milliseconds.
const BUDGET_MS: f32 = 16.6;
/// Time to open the images, before anything is measured.
const WARM_UP: Duration = Duration::from_secs(2);
/// Time for the last movements to end.
const SETTLE: Duration = Duration::from_secs(1);
/// How long the screen is watched without movement.
const STILL: Duration = Duration::from_secs(3);

/// What was measured so far.
pub struct Bench {
    start: Instant,
    duration: Duration,
    pressed: Option<Instant>,
    /// The last frame, if something was still moving after it.
    last_frame: Option<Instant>,
    frame_ms: Vec<f32>,
    press_ms: Vec<f32>,
    still_frames: u32,
}

impl Bench {
    pub fn new(duration: Duration) -> Self {
        Self {
            start: Instant::now(),
            duration,
            pressed: None,
            last_frame: None,
            frame_ms: Vec::new(),
            press_ms: Vec::new(),
            still_frames: 0,
        }
    }

    /// Takes a press, with the moment when it was sent.
    pub fn press(&mut self, sent: Instant) {
        self.pressed.get_or_insert(sent);
    }

    pub fn before_frame(&mut self) {
        let elapsed = self.start.elapsed();
        if elapsed > WARM_UP + self.duration + SETTLE {
            self.still_frames += 1;
        } else if elapsed > WARM_UP {
            let now = Instant::now();
            let last = self.last_frame.replace(now);
            self.frame_ms
                .extend(last.map(|last| (now - last).as_secs_f32() * 1000.0));
        }
    }

    /// `moving` tells whether another frame comes right after this one.
    pub fn after_frame(&mut self, moving: bool) {
        let pressed = self.pressed.take();
        self.press_ms
            .extend(pressed.map(|sent| sent.elapsed().as_secs_f32() * 1000.0));
        if !moving {
            self.last_frame = None;
        }
    }

    pub fn report(&self, games: usize) -> Option<String> {
        let stats = FrameStats::new(&self.frame_ms)?;
        let presses = FrameStats::new(&self.press_ms)?;
        let slowest = self.press_ms.iter().copied().fold(0.0, f32::max);
        let mut text = String::new();
        let _ = write!(
            text,
            "games={games} frames={} p50={:.2} p99={:.2} within={:.4} press_ms={:.2} \
             press_ms_max={slowest:.2} still={}",
            self.frame_ms.len(),
            stats.p50,
            stats.p99,
            stats.share_within(BUDGET_MS),
            presses.p50,
            self.still_frames,
        );
        Some(text)
    }
}

/// Presses buttons from another thread, as the agent does, and then calls `end`. A single game
/// cannot move, so it is opened and left instead.
pub fn drive(
    games: usize,
    duration: Duration,
    press: impl Fn(Button) + Send + 'static,
    end: impl FnOnce() + Send + 'static,
) {
    let (buttons, pause) = match games {
        1 => ([Button::A, Button::B], 900),
        2 => ([Button::Right, Button::Left], 300),
        _ => ([Button::Right, Button::Right], 300),
    };
    thread::spawn(move || {
        thread::sleep(WARM_UP);
        let start = Instant::now();
        while start.elapsed() < duration {
            for button in buttons {
                press(button);
                thread::sleep(Duration::from_millis(pause));
            }
        }
        thread::sleep(SETTLE + STILL);
        end();
    });
}

/// Writes images of invented games to a temporary folder, removed when this is dropped.
pub struct Files(PathBuf);

impl Files {
    pub fn new() -> Result<Self, Box<dyn Error>> {
        let folder = std::env::temp_dir().join(format!("tv-bench-{}", std::process::id()));
        std::fs::create_dir_all(&folder)?;
        Ok(Self(folder))
    }

    pub fn games(&self, count: usize) -> Result<ToUi, Box<dyn Error>> {
        let card = |(index, cover): (usize, RgbaImage)| {
            let cover = image::DynamicImage::from(cover).into_rgb8();
            let file = |name: &str| self.0.join(format!("{index}-{name}.jpg"));
            let resize = |width, height| {
                let part = imageops::crop_imm(&cover, 0, 200, 600, 338).to_image();
                imageops::resize(&part, width, height, FilterType::Nearest)
            };
            let color = cover.get_pixel(30, 30).0;
            let art = Art {
                cover: Some(file("cover")),
                background: Some(file("background")),
                full: Some(file("full")),
                color,
            };
            cover.save(file("cover"))?;
            resize(960, 540).save(file("background"))?;
            resize(2204, 1240).save(file("full"))?;
            Ok(Card {
                id: index.to_string(),
                name: format!("Game {}", index + 1),
                minutes: Some(600),
                last_played: Some(1),
                from_steam: true,
                icon: None,
                art,
            })
        };
        let games = test_covers(count).into_iter().enumerate().map(card);
        Ok(ToUi::Games(games.collect::<Result<_, Box<dyn Error>>>()?))
    }
}

impl Drop for Files {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
