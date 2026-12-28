//! Prepares the images of the games: finds them, cuts them and keeps them on the PC.

use std::fs;
use std::io::{self, Cursor};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use image::imageops::{self, FilterType};
use image::{ImageFormat, ImageReader, Limits, RgbImage};
use serde::{Deserialize, Serialize};
use tv_core::game::{Art, Game, Launch};
use tv_core::names::{clean, search_term};

use crate::store::{Answer, Assets, Store, Unreachable};

/// How long before asking again for what the store did not have.
const ASK_AGAIN: u64 = 7 * 24 * 60 * 60;
/// Largest side of an image that is opened.
const LARGEST_SIDE: u32 = 8192;

/// Measurements of the background in the prototype.
const BACKGROUND: (u32, u32) = (960, 540);
const BACKGROUND_ZOOM: f32 = 1.18;
const BACKGROUND_BLUR: f32 = 0.034;
const SATURATION: f32 = 1.25;
const BRIGHTNESS: (f32, f32) = (0.2, 0.42);
/// Mean light that a background may have, so that white text stays readable.
const LIGHT: f32 = 0.21;

/// The name confirmed by the store, if any, and the images.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Prepared {
    pub name: Option<String>,
    pub art: Art,
}

/// What is known about the images of a game, kept next to them.
#[derive(Debug, Default, Serialize, Deserialize)]
struct Info {
    app: Option<u32>,
    name: Option<String>,
    color: Option<[u8; 3]>,
    /// Whether each image came from the store and not from the files of Steam.
    cover_from_store: bool,
    hero_from_store: bool,
    /// When the store last answered everything, in Unix seconds.
    asked: Option<u64>,
}

/// The images of all games.
pub struct Library {
    folder: PathBuf,
    steam: Option<PathBuf>,
    store: Box<dyn Store>,
}

impl Library {
    /// `data` is the folder of the launcher, and `steam` the one where Steam is.
    pub fn new(data: PathBuf, steam: Option<PathBuf>, store: Box<dyn Store>) -> Self {
        Self {
            folder: data.join("art"),
            steam,
            store,
        }
    }

    /// What can be shown at once, without preparing anything.
    pub fn ready(&self, game: &Game) -> Prepared {
        let mut prepared = self.prepared(game, &self.info(game));
        if prepared.art.cover.is_none() {
            prepared.art.cover = self.local(game, &COVER_FILES);
        }
        prepared
    }

    /// Where the icon of a game is, if it has one.
    pub fn icon(&self, game: &Game) -> PathBuf {
        self.file(game, ICON)
    }

    /// Whether `prepare` has anything to do.
    pub fn is_due(&self, game: &Game) -> bool {
        is_due(&self.info(game), now())
    }

    /// Finds and prepares what is missing. It can take several seconds. `names` are those to look
    /// for in the store, from the best to the worst, for games that did not come from Steam.
    pub fn prepare(&self, game: &Game, names: &[String]) -> Prepared {
        let mut info = self.info(game);
        let now = now();
        if is_due(&info, now) {
            // If it cannot be saved, the art is missing and is tried again on the next start.
            let _ = self.update(game, names, &mut info, now);
        }
        self.prepared(game, &info)
    }

    fn update(&self, game: &Game, names: &[String], info: &mut Info, now: u64) -> io::Result<()> {
        fs::create_dir_all(&self.folder)?;
        let assets = self.assets(game, names, info);
        let mut answered = assets.is_ok();
        let assets = assets.unwrap_or_default();
        let mut fetch = |url: &Option<String>| {
            let image = url.as_ref().map_or(Ok(None), |url| self.image(url));
            answered &= image.is_ok();
            image.ok().flatten()
        };
        let cover = (!info.cover_from_store)
            .then(|| fetch(&assets.cover))
            .flatten();
        let hero = (!info.hero_from_store)
            .then(|| fetch(&assets.hero))
            .flatten();

        let from_store = (cover.is_some(), hero.is_some());
        let local = |files: &[&str], needed: bool| {
            let file = needed.then(|| self.local(game, files)).flatten()?;
            decode(fs::read(file).ok()?)
        };
        let cover = cover.or_else(|| local(&COVER_FILES, !info.cover_from_store));
        let hero = hero.or_else(|| local(&HERO_FILES, !info.hero_from_store));

        if let Some((data, _)) = &cover {
            save(&self.file(game, COVER), data)?;
            info.cover_from_store |= from_store.0;
        }
        if let Some((_, image)) = &hero {
            save(
                &self.file(game, FULL),
                &encode(&widescreen(image, 1.0), ImageFormat::Jpeg)?,
            )?;
            // Without losses, which would show as blocks in the dark gradients.
            save(
                &self.file(game, BLURRED),
                &encode(&background(image), ImageFormat::Png)?,
            )?;
            info.hero_from_store |= from_store.1;
        }
        if let Some((_, image)) = cover
            .as_ref()
            .or(hero.as_ref().filter(|_| info.color.is_none()))
        {
            info.color = Some(main_color(image));
        }
        info.asked = answered.then_some(now);
        save(&self.file(game, INFO), &serde_json::to_vec(info)?)
    }

    fn assets(&self, game: &Game, names: &[String], info: &mut Info) -> Answer<Assets> {
        if let Launch::Steam(app) = game.launch {
            info.app = Some(app);
        }
        for name in names {
            if info.app.is_some() {
                break;
            }
            let wanted = clean(name);
            let found = self.store.search(&search_term(name))?;
            // Only the same name counts, so that the art of another game never shows.
            if let Some((app, name)) = found.into_iter().find(|(_, name)| clean(name) == wanted) {
                info.app = Some(app);
                info.name = Some(name);
            }
        }
        info.app
            .map_or(Ok(Assets::default()), |app| self.store.assets(app))
    }

    fn image(&self, url: &str) -> Answer<Option<(Vec<u8>, RgbImage)>> {
        let Some(data) = self.store.download(url)? else {
            return Ok(None);
        };
        decode(data).map(Some).ok_or(Unreachable)
    }

    fn prepared(&self, game: &Game, info: &Info) -> Prepared {
        let existing = |kind| Some(self.file(game, kind)).filter(|file| file.is_file());
        Prepared {
            name: info.name.clone(),
            art: Art {
                cover: existing(COVER),
                background: existing(BLURRED),
                full: existing(FULL),
                color: info.color.unwrap_or(Art::default().color),
            },
        }
    }

    fn info(&self, game: &Game) -> Info {
        let text = fs::read(self.file(game, INFO)).ok();
        text.and_then(|text| serde_json::from_slice(&text).ok())
            .unwrap_or_default()
    }

    fn file(&self, game: &Game, kind: &str) -> PathBuf {
        self.folder.join(format!("{}{kind}", game.id))
    }

    /// Looks for one of these files where Steam keeps the images of a game, or one folder down.
    fn local(&self, game: &Game, files: &[&str]) -> Option<PathBuf> {
        let Launch::Steam(app) = game.launch else {
            return None;
        };
        let folder = self
            .steam
            .as_ref()?
            .join(r"appcache\librarycache")
            .join(app.to_string());
        let inner = fs::read_dir(&folder)
            .ok()?
            .flatten()
            .map(|entry| entry.path());
        let folders: Vec<PathBuf> = std::iter::once(folder).chain(inner).collect();
        files
            .iter()
            .flat_map(|file| folders.iter().map(move |folder| folder.join(file)))
            .find(|file| file.is_file())
    }
}

/// In Unix seconds.
fn now() -> u64 {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    now.map_or(0, |now| now.as_secs())
}

fn is_due(info: &Info, now: u64) -> bool {
    let complete = info.cover_from_store && info.hero_from_store;
    info.asked
        .is_none_or(|asked| !complete && now.saturating_sub(asked) >= ASK_AGAIN)
}

/// Ends of the names of the files of each game.
const COVER: &str = "-cover.jpg";
const FULL: &str = "-full.jpg";
const BLURRED: &str = "-background.png";
const ICON: &str = "-icon.png";
const INFO: &str = ".json";

/// Names that Steam gives to its own files.
const COVER_FILES: [&str; 2] = ["library_600x900.jpg", "library_capsule.jpg"];
const HERO_FILES: [&str; 1] = ["library_hero.jpg"];

/// Writes to a second file first, so that nobody reads half of an image.
fn save(file: &Path, data: &[u8]) -> io::Result<()> {
    let new = file.with_added_extension("new");
    fs::write(&new, data)?;
    fs::rename(new, file)
}

/// Opens an image, whatever the end of its name says.
pub fn open(data: &[u8]) -> Option<RgbImage> {
    let mut reader = ImageReader::new(Cursor::new(data))
        .with_guessed_format()
        .ok()?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(LARGEST_SIDE);
    limits.max_image_height = Some(LARGEST_SIDE);
    reader.limits(limits);
    Some(reader.decode().ok()?.into_rgb8())
}

fn decode(data: Vec<u8>) -> Option<(Vec<u8>, RgbImage)> {
    let image = open(&data)?;
    Some((data, image))
}

fn encode(image: &RgbImage, format: ImageFormat) -> io::Result<Vec<u8>> {
    let mut data = Cursor::new(Vec::new());
    image
        .write_to(&mut data, format)
        .map_err(io::Error::other)?;
    Ok(data.into_inner())
}

/// The center of an image, as wide as a screen, taking only what a zoom of `zoom` leaves in view.
fn widescreen(image: &RgbImage, zoom: f32) -> RgbImage {
    let (width, height) = (image.width() as f32, image.height() as f32);
    let ratio = BACKGROUND.0 as f32 / BACKGROUND.1 as f32;
    let view = (width.min(height * ratio) / zoom).max(1.0);
    let (view_width, view_height) = (view as u32, ((view / ratio) as u32).max(1));
    let (x, y) = (
        (image.width() - view_width) / 2,
        (image.height() - view_height) / 2,
    );
    imageops::crop_imm(image, x, y, view_width, view_height).to_image()
}

/// The image that goes behind the row: blurred, and darker the brighter the art is.
pub fn background(art: &RgbImage) -> RgbImage {
    let (width, height) = BACKGROUND;
    let view = widescreen(art, BACKGROUND_ZOOM);
    let small = imageops::resize(&view, width, height, FilterType::Triangle);
    let mut image = imageops::fast_blur(&small, BACKGROUND_BLUR * width as f32);

    let total: f32 = image.pixels().map(|pixel| luminance(pixel.0)).sum();
    let mean = total / (width * height) as f32 / 255.0;
    let brightness = (LIGHT / mean).clamp(BRIGHTNESS.0, BRIGHTNESS.1);
    let mut noise = 1u32;
    for pixel in image.pixels_mut() {
        let gray = luminance(pixel.0);
        // Less than one level of noise hides the bands of a dark gradient.
        noise = noise.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let grain = (noise >> 16) as f32 / 65_536.0;
        pixel.0 = pixel.0.map(|c| {
            let color = gray + (f32::from(c) - gray) * SATURATION;
            (color * brightness + grain).clamp(0.0, 255.0) as u8
        });
    }
    image
}

fn luminance([red, green, blue]: [u8; 3]) -> f32 {
    0.2126 * f32::from(red) + 0.7152 * f32::from(green) + 0.0722 * f32::from(blue)
}

/// The color that stands out in an image, or the default one if it is gray.
pub fn main_color(image: &RgbImage) -> [u8; 3] {
    const HUES: usize = 12;
    let small = imageops::thumbnail(image, 64, 96);
    // For each hue, the sum of the colors and of their weights.
    let mut hues = [([0.0f32; 3], 0.0f32); HUES];
    for pixel in small.pixels() {
        let [red, green, blue] = pixel.0.map(|c| f32::from(c) / 255.0);
        let (max, min) = (red.max(green).max(blue), red.min(green).min(blue));
        let range = max - min;
        if range < 0.08 {
            continue;
        }
        let sixth = if max == red {
            ((green - blue) / range).rem_euclid(6.0)
        } else if max == green {
            (blue - red) / range + 2.0
        } else {
            (red - green) / range + 4.0
        };
        // Saturation times value.
        let weight = range;
        // Half a step ahead, so that pure red is in the middle of its hue.
        let (sum, weights) = &mut hues[(sixth * 2.0 + 0.5) as usize % HUES];
        for (sum, c) in sum.iter_mut().zip([red, green, blue]) {
            *sum += c * weight;
        }
        *weights += weight;
    }
    let (sum, weight) = hues
        .into_iter()
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .unwrap_or_default();
    if weight < 1.0 {
        return Art::default().color;
    }
    sum.map(|c| (c / weight * 255.0).round() as u8)
}
#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::io::Cursor;
    use std::rc::Rc;

    use image::Rgb;
    use tv_core::game::Launch;

    use super::*;
    use crate::store::{Answer, Assets, Offline, Unreachable};

    const RED: Rgb<u8> = Rgb([200, 30, 30]);
    const BLUE: Rgb<u8> = Rgb([30, 30, 200]);

    fn jpeg(color: Rgb<u8>) -> Vec<u8> {
        let mut data = Cursor::new(Vec::new());
        RgbImage::from_pixel(320, 180, color)
            .write_to(&mut data, ImageFormat::Jpeg)
            .unwrap();
        data.into_inner()
    }

    /// A store with one game, whose images are the given data, and a count of the questions.
    #[derive(Clone)]
    struct Fake {
        name: &'static str,
        image: Answer<Option<Vec<u8>>>,
        asked: Rc<Cell<u32>>,
    }

    // The tests use it in a single thread.
    unsafe impl Send for Fake {}

    impl Fake {
        fn new(name: &'static str, image: Answer<Option<Vec<u8>>>) -> Self {
            Self {
                name,
                image,
                asked: Rc::default(),
            }
        }
    }

    impl Store for Fake {
        fn assets(&self, app: u32) -> Answer<Assets> {
            self.asked.set(self.asked.get() + 1);
            assert_eq!(app, 7);
            Ok(Assets {
                cover: Some("cover".into()),
                hero: Some("hero".into()),
            })
        }

        fn search(&self, _: &str) -> Answer<Vec<(u32, String)>> {
            self.asked.set(self.asked.get() + 1);
            Ok(vec![(9, "Something else".into()), (7, self.name.into())])
        }

        fn download(&self, _: &str) -> Answer<Option<Vec<u8>>> {
            self.asked.set(self.asked.get() + 1);
            self.image.clone()
        }
    }

    /// Folders for the data and for Steam, removed at the end.
    struct Folders(PathBuf);

    impl Folders {
        fn new(name: &str) -> Self {
            Self(std::env::temp_dir().join(format!("tv-art-{}-{name}", std::process::id())))
        }

        /// Puts blue images where Steam keeps its own.
        fn with_local_art(self) -> Self {
            let cache = self.0.join(r"steam\appcache\librarycache\7");
            fs::create_dir_all(cache.join("hash")).unwrap();
            fs::write(cache.join("library_600x900.jpg"), jpeg(BLUE)).unwrap();
            fs::write(cache.join(r"hash\library_hero.jpg"), jpeg(BLUE)).unwrap();
            self
        }

        fn library(&self, store: impl Store + 'static) -> Library {
            Library::new(
                self.0.join("data"),
                Some(self.0.join("steam")),
                Box::new(store),
            )
        }
    }

    impl Drop for Folders {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn game(launch: Launch) -> Game {
        let (id, name) = ("g".into(), "Forza Horizon 6".into());
        Game {
            id,
            name,
            folder: PathBuf::new(),
            launch,
            minutes: None,
            last_played: None,
        }
    }

    fn color_of(file: &Option<PathBuf>) -> [u8; 3] {
        open(&fs::read(file.as_ref().unwrap()).unwrap())
            .unwrap()
            .get_pixel(5, 5)
            .0
    }

    #[track_caller]
    fn near(actual: [u8; 3], expected: Rgb<u8>) {
        let close = actual
            .iter()
            .zip(expected.0)
            .all(|(a, e)| a.abs_diff(e) < 12);
        assert!(close, "{actual:?} is not {expected:?}");
    }

    #[test]
    fn local_art_shows_without_internet() {
        let folders = Folders::new("local").with_local_art();
        let library = folders.library(Offline);
        let game = game(Launch::Steam(7));
        near(color_of(&library.ready(&game).art.cover), BLUE);
        let art = library.prepare(&game, &[]).art;
        near(color_of(&art.cover), BLUE);
        near(color_of(&art.full), BLUE);
        near(art.color, BLUE);
        assert!(art.background.is_some());
        assert_eq!(library.ready(&game).art, art);
    }

    #[test]
    fn a_download_replaces_local_art() {
        let folders = Folders::new("replace").with_local_art();
        let game = game(Launch::Steam(7));
        folders.library(Offline).prepare(&game, &[]);
        let store = Fake::new("", Ok(Some(jpeg(RED))));
        let art = folders.library(store).prepare(&game, &[]).art;
        near(color_of(&art.cover), RED);
        near(color_of(&art.full), RED);
        near(art.color, RED);
    }

    #[test]
    fn a_broken_download_is_not_kept() {
        let folders = Folders::new("broken").with_local_art();
        let game = game(Launch::Steam(7));
        let broken = jpeg(RED)[..200].to_vec();
        let library = folders.library(Fake::new("", Ok(Some(broken))));
        near(color_of(&library.prepare(&game, &[]).art.cover), BLUE);
        for file in fs::read_dir(folders.0.join(r"data\art")).unwrap() {
            let name = file.unwrap().file_name().to_string_lossy().into_owned();
            assert!(!name.ends_with(".new"), "{name} was left behind");
        }
    }

    #[test]
    fn accepts_only_the_exact_name() {
        let folders = Folders::new("name");
        let game = game(Launch::Program("g.exe".into()));
        let names = ["Nothing".into(), "Forza Horizon 6".into()];
        let wrong = Fake::new("Forza Horizon 5", Ok(Some(jpeg(RED))));
        let nothing = folders.library(wrong).prepare(&game, &names);
        assert_eq!(
            nothing,
            Prepared {
                name: None,
                art: Art::default()
            }
        );

        let folders = Folders::new("exact");
        let right = Fake::new("FORZA Horizon\u{2122} VI", Ok(Some(jpeg(RED))));
        let library = folders.library(right);
        let found = library.prepare(&game, &names);
        assert_eq!(found.name.as_deref(), Some("FORZA Horizon\u{2122} VI"));
        near(color_of(&found.art.cover), RED);
        assert_eq!(library.ready(&game), found);
    }

    #[test]
    fn asks_again_only_after_a_failure() {
        let folders = Folders::new("again");
        let game = game(Launch::Program("g.exe".into()));
        let names = ["Forza Horizon 6".into()];
        for (store, again) in [
            (Fake::new("Forza Horizon 6", Err(Unreachable)), true),
            (Fake::new("Other", Ok(None)), false),
        ] {
            let library = folders.library(store.clone());
            library.prepare(&game, &names);
            assert_eq!(library.is_due(&game), again);
            let before = store.asked.get();
            library.prepare(&game, &names);
            assert_eq!(store.asked.get() > before, again);
        }
    }

    #[test]
    fn white_art_is_darkened_more() {
        let mean = |level| {
            let image = background(&RgbImage::from_pixel(320, 180, Rgb([level; 3])));
            assert_eq!(image.dimensions(), (960, 540));
            image.as_raw().iter().map(|c| f32::from(*c)).sum::<f32>() / image.as_raw().len() as f32
        };
        assert!((mean(100) - 42.0).abs() < 2.0);
        assert!((mean(255) - 53.5).abs() < 2.0);
    }

    #[test]
    fn color_ignores_gray() {
        let mixed = RgbImage::from_fn(90, 90, |x, _| if x < 30 { RED } else { Rgb([120; 3]) });
        near(main_color(&mixed), RED);
        let gray = RgbImage::from_pixel(9, 9, Rgb([120; 3]));
        assert_eq!(main_color(&gray), Art::default().color);
    }
}
