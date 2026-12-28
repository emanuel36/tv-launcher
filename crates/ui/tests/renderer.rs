//! Draws the carousel at 4K without a window and checks single pixels.

use std::pin::pin;
use std::task::{Context, Poll, Waker};

use image::{Rgba, RgbaImage};
use slint::wgpu_30::wgpu;
use tv_core::carousel::{Placement, layout};
use tv_ui::renderer::CarouselRenderer;

/// Color of the games. Black, so that their glow does not add light to the pixels.
const BLACK: [u8; 3] = [0; 3];

const WIDTH: u32 = 3840;
const HEIGHT: u32 = 2160;
const COLORS: [[u8; 4]; 5] = [
    [255, 0, 0, 255],
    [0, 255, 0, 255],
    [0, 0, 255, 255],
    [255; 4],
    [255, 255, 0, 255],
];

fn wait<T>(future: impl Future<Output = T>) -> T {
    let mut future = pin!(future);
    let mut context = Context::from_waker(Waker::noop());
    loop {
        if let Poll::Ready(value) = future.as_mut().poll(&mut context) {
            return value;
        }
        std::thread::yield_now();
    }
}

fn device() -> (wgpu::Device, wgpu::Queue) {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let adapter = wait(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        ..Default::default()
    }))
    .expect("a graphics card");
    wait(adapter.request_device(&wgpu::DeviceDescriptor::default())).expect("a device")
}

/// Pixels of a drawn frame.
struct Frame(Vec<u8>);

impl Frame {
    fn at(&self, x: u32, y: u32) -> [u8; 4] {
        let start = ((y * WIDTH + x) * 4) as usize;
        self.0[start..start + 4].try_into().unwrap()
    }
}

fn draw(count: usize) -> Frame {
    draw_placements(&layout(count, 0.0))
}

fn draw_placements(placements: &[Placement]) -> Frame {
    draw_after(placements, |_| {})
}

fn cover(color: [u8; 4]) -> RgbaImage {
    RgbaImage::from_pixel(600, 900, Rgba(color))
}

/// Draws the covers of `COLORS`, after a change to them.
fn draw_after(placements: &[Placement], change: impl FnOnce(&mut CarouselRenderer)) -> Frame {
    let (device, queue) = device();
    let mut renderer = CarouselRenderer::new(device.clone(), queue.clone(), WIDTH, HEIGHT);
    for (game, color) in COLORS.into_iter().enumerate() {
        renderer.set_cover(game, BLACK, Some(&cover(color)));
    }
    change(&mut renderer);
    let texture = renderer.render(placements);

    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: u64::from(WIDTH * HEIGHT * 4),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&Default::default());
    encoder.copy_texture_to_buffer(
        texture.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(WIDTH * 4),
                rows_per_image: None,
            },
        },
        texture.size(),
    );
    queue.submit([encoder.finish()]);
    buffer.map_async(wgpu::MapMode::Read, .., |result| result.unwrap());
    device
        .poll(wgpu::PollType::Wait {
            submission_index: None,
            timeout: None,
        })
        .unwrap();
    Frame(buffer.get_mapped_range(..).unwrap().to_vec())
}

#[track_caller]
fn near(actual: [u8; 4], expected: [u8; 4], tolerance: u8) {
    let close = actual
        .iter()
        .zip(expected)
        .all(|(a, e)| a.abs_diff(e) <= tolerance);
    assert!(close, "{actual:?} is not {expected:?}");
}

#[test]
fn selected_cover_fills_the_center() {
    near(draw(5).at(1920, 965), [255, 0, 0, 255], 2);
}

#[test]
fn corners_are_rounded() {
    let [red, ..] = draw(5).at(1482, 307);
    assert!(red < 10, "the corner has red {red}");
}

#[test]
fn neighbor_is_darker() {
    near(draw(5).at(2784, 965), [0, 138, 0, 255], 4);
}

#[test]
fn empty_list_draws_nothing() {
    let frame = draw(0);
    assert!(frame.0.iter().all(|byte| *byte == 0));
}

#[test]
fn reuses_covers_out_of_range_safely() {
    near(draw(7).at(1920, 965), [255, 0, 0, 255], 2);
}

/// Slint multiplies the color by the alpha, so it must not be multiplied already.
#[test]
fn color_of_a_fading_cover_is_not_darkened() {
    let mut placements = layout(1, 0.0);
    placements[0].alpha = 0.5;
    // The shadow behind the cover shows through it, which adds alpha and darkens it.
    let [red, green, blue, alpha] = draw_placements(&placements).at(1920, 965);
    let shadow = 0.5 * 0.6;
    let glow = 0.5 * 0.533;
    let expected_alpha = 1.0 - 0.5 * (1.0 - shadow) * (1.0 - glow);
    near(
        [red, green, blue, alpha],
        [
            (255.0 * 0.5 / expected_alpha) as u8,
            0,
            0,
            (255.0 * expected_alpha) as u8,
        ],
        3,
    );
}

#[test]
fn replacing_one_cover_keeps_the_others() {
    let frame = draw_after(&layout(5, 0.0), |renderer| {
        renderer.set_cover(0, BLACK, Some(&cover([0, 0, 255, 255])));
    });
    near(frame.at(1920, 965), [0, 0, 255, 255], 2);
    near(frame.at(2784, 965), [0, 138, 0, 255], 4);
}

#[test]
fn a_new_order_keeps_the_covers() {
    let frame = draw_after(&layout(2, 0.0), |renderer| {
        renderer.arrange(&[Some(1), None])
    });
    near(frame.at(1920, 965), [0, 255, 0, 255], 2);
}

#[test]
fn a_game_without_a_cover_has_its_color() {
    let frame = draw_after(&layout(5, 0.0), |r| r.set_cover(0, [200, 40, 40], None));
    near(frame.at(1500, 400), [180, 37, 37, 255], 12);
    near(frame.at(2300, 1500), [30, 16, 20, 255], 14);
}

#[test]
fn the_selected_game_glows() {
    let frame = draw_after(&layout(1, 0.0), |r| r.set_cover(0, [255, 0, 0], None));
    let [red, green, _, near_alpha] = frame.at(1440, 965);
    let [.., far_alpha] = frame.at(1200, 965);
    assert!(red > 60 && green == 0 && near_alpha > far_alpha + 20);
    assert_eq!(frame.at(800, 965)[3], 0);
}
