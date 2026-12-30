//! Fullscreen interface of the launcher.

use image::{Rgba, RgbaImage};

pub mod images;
pub mod renderer;
pub mod screen;
pub mod specs;
pub mod system;

/// Covers for the proof and its measurement, each with its own color and a grid. Real art never
/// goes into the repository.
pub fn test_covers(count: usize) -> Vec<RgbaImage> {
    const GRID: u32 = 60;
    (0..count)
        .map(|index| {
            // Steps of the golden ratio keep neighbors far apart in color.
            let turn = index as f32 * 0.618_034 * std::f32::consts::TAU;
            let channel = |shift: f32| (140.0 + 100.0 * (turn + shift).cos()) as u8;
            let [red, green, blue] = [0.0, 2.1, 4.2].map(channel);
            RgbaImage::from_fn(600, 900, |x, y| {
                let on_line = x % GRID < 3 || y % GRID < 3;
                let light = if on_line { 60 } else { 0 };
                let shade = (y / 12) as u8;
                Rgba([red, green, blue, 0].map(|c| c.saturating_add(light).saturating_sub(shade)))
            })
        })
        .map(|mut cover| {
            cover.pixels_mut().for_each(|pixel| pixel.0[3] = 255);
            cover
        })
        .collect()
}
