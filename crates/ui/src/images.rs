//! Opens images away from the thread of the interface, which must never wait for them.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;

use image::imageops::{self, FilterType};
use image::{DynamicImage, ImageReader, Rgba, RgbaImage};
use slint::{Rgb8Pixel, Rgba8Pixel, SharedPixelBuffer};
use tv_core::game::Card;

pub type Pixels = SharedPixelBuffer<Rgb8Pixel>;
pub type ClearPixels = SharedPixelBuffer<Rgba8Pixel>;

/// Darker end of the card of a game without a cover.
const CARD_END: [u8; 3] = [0x0b, 0x0c, 0x10];
/// Size of that card.
const CARD: (u32, u32) = (600, 900);
/// Side of the icon on it, and how far its center is from the top.
const ICON: u32 = 256;
const ICON_CENTER: u32 = 360;
/// Radius of the corners, in parts of the width: 0.8 of 11.2 in the grid, and 0.9 of 25 when large.
const THUMB_CORNER: f32 = 0.8 / 11.2;
const PICTURE_CORNER: f32 = 0.9 / 25.0;
/// How much color is left in the cover of a game that is off.
const FADED: f32 = 0.35;

/// What the picture of a game is made from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Face {
    pub cover: Option<PathBuf>,
    /// Drawn on a card of the color, when there is no cover.
    pub icon: Option<PathBuf>,
    pub color: [u8; 3],
}

impl Face {
    pub fn of(game: &Card) -> Self {
        Self {
            cover: game.art.cover.clone(),
            icon: game.icon.clone(),
            color: game.art.color,
        }
    }

    /// There is a file to open. Otherwise the picture is only a color.
    pub fn has_files(&self) -> bool {
        self.cover.is_some() || self.icon.is_some()
    }
}

pub enum Request {
    /// For the row of the main screen.
    Cover { id: String, face: Face },
    /// For the grid, with this width.
    Thumb { id: String, face: Face, width: u32 },
    /// A single large picture. A newer one replaces it.
    Picture { ticket: u64, face: Face, width: u32 },
    /// The large images of the selected game. A newer one replaces it.
    Selected {
        ticket: u64,
        background: Option<PathBuf>,
        full: Option<PathBuf>,
    },
}

/// An image that is ready, or `None` if there is no file or it is broken.
pub enum Opened {
    Cover {
        id: String,
        face: Face,
        image: Option<RgbaImage>,
    },
    /// As it is, and with less color. Both have round corners.
    Thumb {
        id: String,
        face: Face,
        image: ClearPixels,
        faded: ClearPixels,
    },
    Picture {
        ticket: u64,
        image: ClearPixels,
    },
    Background {
        ticket: u64,
        image: Option<Pixels>,
    },
    Full {
        ticket: u64,
        image: Option<Pixels>,
    },
}

/// Starts the thread. It ends when the returned sender is dropped.
pub fn start(send: impl Fn(Opened) + Send + 'static) -> Sender<Request> {
    let (sender, requests) = channel();
    thread::spawn(move || run(&requests, send));
    sender
}

fn run(requests: &Receiver<Request>, send: impl Fn(Opened)) {
    let (mut covers, mut thumbs) = (VecDeque::new(), VecDeque::new());
    let (mut selected, mut picture) = (None, None);
    loop {
        let is_idle =
            covers.is_empty() && thumbs.is_empty() && selected.is_none() && picture.is_none();
        let first = if is_idle {
            let Ok(first) = requests.recv() else { return };
            Some(first)
        } else {
            None
        };
        for request in first.into_iter().chain(requests.try_iter()) {
            match request {
                Request::Cover { id, face } => covers.push_back((id, face)),
                Request::Thumb { id, face, width } => thumbs.push_back((id, face, width)),
                Request::Picture {
                    ticket,
                    face,
                    width,
                } => picture = Some((ticket, face, width)),
                Request::Selected {
                    ticket,
                    background,
                    full,
                } => selected = Some((ticket, background, full)),
            }
        }
        // What the user looks at now goes first.
        if let Some((ticket, background, full)) = selected.take() {
            let image = background.and_then(|file| pixels(&file));
            send(Opened::Background { ticket, image });
            let image = full.and_then(|file| pixels(&file));
            send(Opened::Full { ticket, image });
        } else if let Some((ticket, face, width)) = picture.take() {
            let image = clear(&small(&draw(&face), width, PICTURE_CORNER));
            send(Opened::Picture { ticket, image });
        } else if let Some((id, face, width)) = thumbs.pop_front() {
            let mut image = small(&draw(&face), width, THUMB_CORNER);
            let normal = clear(&image);
            image.pixels_mut().for_each(fade);
            send(Opened::Thumb {
                id,
                face,
                image: normal,
                faded: clear(&image),
            });
        } else if let Some((id, face)) = covers.pop_front() {
            let image = drawn(&face);
            send(Opened::Cover { id, face, image });
        }
    }
}

fn draw(face: &Face) -> RgbaImage {
    drawn(face).unwrap_or_else(|| plain_card(face.color))
}

/// The cover, or the icon on a card. `None` if no file could be opened.
fn drawn(face: &Face) -> Option<RgbaImage> {
    let cover = face.cover.as_deref().and_then(open);
    cover
        .map(DynamicImage::into_rgba8)
        .or_else(|| icon_card(face))
}

fn icon_card(face: &Face) -> Option<RgbaImage> {
    let icon = open(face.icon.as_deref()?)?.into_rgba8();
    let icon = imageops::resize(&icon, ICON, ICON, FilterType::Triangle);
    let plain = plain_card(face.color);
    let mut card = imageops::resize(&plain, CARD.0, CARD.1, FilterType::Triangle);
    let (x, y) = ((CARD.0 - ICON) / 2, ICON_CENTER - ICON / 2);
    imageops::overlay(&mut card, &icon, x.into(), y.into());
    Some(card)
}

/// A card that goes from a color to almost black, as the prototype has it.
pub fn plain_card(color: [u8; 3]) -> RgbaImage {
    let (width, height) = (230.0f32, 345.0f32);
    let (sin, cos) = 160f32.to_radians().sin_cos();
    let length = width * sin.abs() + height * cos.abs();
    RgbaImage::from_fn(width as u32, height as u32, |x, y| {
        let (x, y) = (x as f32 + 0.5 - width / 2.0, y as f32 + 0.5 - height / 2.0);
        let place = (x * sin - y * cos) / length + 0.5;
        let mix = |i: usize| {
            let (from, to) = (f32::from(color[i]), f32::from(CARD_END[i]));
            (from + (to - from) * place).round() as u8
        };
        Rgba([mix(0), mix(1), mix(2), 255])
    })
}

/// Cuts it to the shape of a cover, with this width and round corners.
fn small(image: &RgbaImage, width: u32, corner: f32) -> RgbaImage {
    let width = width.max(1);
    let height = width * 3 / 2;
    let image = DynamicImage::from(image.clone());
    let mut image = image
        .resize_to_fill(width, height, FilterType::Triangle)
        .into_rgba8();
    let radius = width as f32 * corner;
    let (right, bottom) = (width as f32 - radius, height as f32 - radius);
    for (x, y, pixel) in image.enumerate_pixels_mut() {
        let (x, y) = (x as f32 + 0.5, y as f32 + 0.5);
        let out = |at: f32, end: f32| (radius - at).max(at - end).max(0.0);
        let distance = out(x, right).hypot(out(y, bottom));
        let covered = (radius - distance + 0.5).clamp(0.0, 1.0);
        pixel.0[3] = (f32::from(pixel.0[3]) * covered).round() as u8;
    }
    image
}

fn fade(pixel: &mut Rgba<u8>) {
    let [red, green, blue, _] = pixel.0.map(f32::from);
    let light = 0.2126 * red + 0.7152 * green + 0.0722 * blue;
    for channel in &mut pixel.0[..3] {
        *channel = (light + (f32::from(*channel) - light) * FADED).round() as u8;
    }
}

fn open(file: &Path) -> Option<DynamicImage> {
    // The end of the name may not be the real format.
    let reader = ImageReader::open(file).ok()?.with_guessed_format().ok()?;
    reader.decode().ok()
}

fn pixels(file: &Path) -> Option<Pixels> {
    let image = open(file)?.into_rgb8();
    let (width, height) = image.dimensions();
    Some(Pixels::clone_from_slice(image.as_raw(), width, height))
}

fn clear(image: &RgbaImage) -> ClearPixels {
    let (width, height) = image.dimensions();
    ClearPixels::clone_from_slice(image.as_raw(), width, height)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corners_are_round_and_the_rest_is_whole() {
        let image = RgbaImage::from_pixel(600, 900, Rgba([200, 100, 50, 255]));
        let image = small(&image, 112, THUMB_CORNER);
        assert_eq!(image.dimensions(), (112, 168));
        for (x, y) in [(0, 0), (111, 0), (0, 167), (111, 167)] {
            assert_eq!(image.get_pixel(x, y).0[3], 0);
        }
        for (x, y) in [(56, 0), (0, 80), (56, 84), (111, 80)] {
            assert_eq!(image.get_pixel(x, y).0, [200, 100, 50, 255]);
        }
    }

    #[test]
    fn a_broken_cover_leaves_the_icon_or_the_color() {
        let folder = std::env::temp_dir().join(format!("tv-face-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let (cover, icon) = (folder.join("cover.jpg"), folder.join("icon.png"));
        std::fs::write(&cover, "broken").unwrap();
        let red = Rgba([255, 0, 0, 255]);
        RgbaImage::from_pixel(8, 8, red).save(&icon).unwrap();
        let mut face = Face {
            cover: Some(cover),
            icon: Some(icon),
            color: [10, 20, 30],
        };
        let card = drawn(&face).unwrap();
        std::fs::remove_dir_all(&folder).unwrap();
        assert_eq!(*card.get_pixel(300, ICON_CENTER), red);
        assert_ne!(*card.get_pixel(300, 800), red);
        face.icon = None;
        assert!(drawn(&face).is_none());
        assert_eq!(draw(&face).dimensions(), (230, 345));
    }
}
