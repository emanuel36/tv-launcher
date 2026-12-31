//! Opens images away from the thread of the interface, which must never wait for them.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;

use image::{DynamicImage, ImageReader, RgbaImage};
use slint::{Rgb8Pixel, SharedPixelBuffer};

pub type Pixels = SharedPixelBuffer<Rgb8Pixel>;

pub enum Request {
    Cover {
        id: String,
        file: PathBuf,
    },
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
        file: PathBuf,
        image: Option<RgbaImage>,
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
    let mut covers = VecDeque::new();
    let mut selected = None;
    loop {
        let first = if covers.is_empty() && selected.is_none() {
            let Ok(first) = requests.recv() else { return };
            Some(first)
        } else {
            None
        };
        for request in first.into_iter().chain(requests.try_iter()) {
            match request {
                Request::Cover { id, file } => covers.push_back((id, file)),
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
        } else if let Some((id, file)) = covers.pop_front() {
            let image = open(&file).map(DynamicImage::into_rgba8);
            send(Opened::Cover { id, file, image });
        }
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
