//! Draws the covers of the Showcase into a texture that Slint shows as an image.

use image::imageops::thumbnail;
use image::{Rgba, RgbaImage};
use slint::wgpu_30::wgpu;
use tv_core::carousel::Placement;
use wgpu::util::DeviceExt;

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const SAMPLES: u32 = 4;
/// Numbers in each instance: center, turn, look and glow, as in the shader.
const INSTANCE_FLOATS: usize = 12;
/// Darker end of the card of a game without a cover.
const CARD_END: [u8; 3] = [0x0b, 0x0c, 0x10];

/// What is drawn for a game.
#[derive(Clone)]
struct Card {
    image: wgpu::BindGroup,
    color: [f32; 3],
}

/// Draws covers with perspective, round corners and shadows on a transparent background.
pub struct CarouselRenderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    size: wgpu::Extent3d,
    /// Used in turns, so that Slint never reads the one being drawn.
    targets: [wgpu::Texture; 2],
    next_target: usize,
    smooth: wgpu::TextureView,
    /// The smoothed drawing, with the color already multiplied by the alpha.
    blended: wgpu::TextureView,
    /// Reads `blended`.
    blended_group: wgpu::BindGroup,
    cover_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    cover_pipeline: wgpu::RenderPipeline,
    shadow_pipeline: wgpu::RenderPipeline,
    glow_pipeline: wgpu::RenderPipeline,
    /// Undoes that multiplication, as Slint does it again.
    straight_pipeline: wgpu::RenderPipeline,
    cards: Vec<Option<Card>>,
}

impl CarouselRenderer {
    /// `width` and `height` are the size of the texture, in pixels.
    pub fn new(device: wgpu::Device, queue: wgpu::Queue, width: u32, height: u32) -> Self {
        let size = wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        };
        let shader = device.create_shader_module(wgpu::include_wgsl!("carousel.wgsl"));
        let cover_layout = cover_layout(&device);
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            anisotropy_clamp: 4,
            ..Default::default()
        });
        let blended = create_target(&device, size).create_view(&Default::default());
        let instances = [Some(wgpu::VertexBufferLayout {
            array_stride: (INSTANCE_FLOATS * size_of::<f32>()) as u64,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &wgpu::vertex_attr_array![
                0 => Float32x2, 1 => Float32x2, 2 => Float32x4, 3 => Float32x4
            ],
        })];
        let pipeline = |name: &str, group, buffers, samples| {
            create_pipeline(&device, &shader, name, group, buffers, samples)
        };
        Self {
            size,
            targets: [create_target(&device, size), create_target(&device, size)],
            next_target: 0,
            smooth: create_smooth_target(&device, size),
            blended_group: create_group(&device, &cover_layout, &blended, &sampler),
            blended,
            cover_pipeline: pipeline("cover", Some(&cover_layout), &instances, SAMPLES),
            shadow_pipeline: pipeline("shadow", None, &instances, SAMPLES),
            glow_pipeline: pipeline("glow", None, &instances, SAMPLES),
            straight_pipeline: pipeline("straight", Some(&cover_layout), &[], 1),
            sampler,
            cover_layout,
            cards: Vec::new(),
            device,
            queue,
        }
    }

    /// Sets how the game with this index looks. Without a cover, it is a card of its color.
    pub fn size(&self) -> (u32, u32) {
        (self.size.width, self.size.height)
    }

    pub fn set_cover(&mut self, game: usize, color: [u8; 3], cover: Option<&RgbaImage>) {
        let image = match cover {
            Some(cover) => self.upload(cover),
            None => self.upload(&plain_card(color)),
        };
        if self.cards.len() <= game {
            self.cards.resize(game + 1, None);
        }
        let color = color.map(|c| f32::from(c) / 255.0);
        self.cards[game] = Some(Card { image, color });
    }

    /// Changes the list of games. Each one is given by its index in the old list, or `None` if it
    /// is new, and then it is not drawn until it has a cover.
    pub fn arrange(&mut self, games: &[Option<usize>]) {
        let old = |game: &Option<usize>| self.cards.get((*game)?).cloned().flatten();
        self.cards = games.iter().map(old).collect();
    }

    /// Draws one frame, with the color not multiplied by the alpha, as Slint expects. Games that
    /// were not set are skipped.
    pub fn render(&mut self, placements: &[Placement]) -> wgpu::Texture {
        let screen_height = 100.0 * self.size.height as f32 / self.size.width as f32;
        let drawn: Vec<(&Placement, &Card)> = placements
            .iter()
            .filter_map(|p| Some((p, self.cards.get(p.game)?.as_ref()?)))
            .collect();
        let instances: Vec<u8> = drawn
            .iter()
            .flat_map(|(placement, card)| instance(placement, card.color, screen_height))
            .flat_map(f32::to_le_bytes)
            .collect();
        let instances = self
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("covers"),
                contents: &instances,
                usage: wgpu::BufferUsages::VERTEX,
            });

        let target = self.targets[self.next_target].clone();
        self.next_target = 1 - self.next_target;
        let view = target.create_view(&Default::default());
        let mut encoder = self.device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("carousel"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.smooth,
                    depth_slice: None,
                    resolve_target: Some(&self.blended),
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Discard,
                    },
                })],
                ..Default::default()
            });
            if !drawn.is_empty() {
                pass.set_vertex_buffer(0, instances.slice(..));
            }
            for (index, (placement, card)) in (0u32..).zip(&drawn) {
                if placement.selected > 0.0 {
                    pass.set_pipeline(&self.glow_pipeline);
                    pass.draw(0..4, index..index + 1);
                }
                pass.set_pipeline(&self.shadow_pipeline);
                pass.draw(0..4, index..index + 1);
                pass.set_pipeline(&self.cover_pipeline);
                pass.set_bind_group(0, &card.image, &[]);
                pass.draw(0..4, index..index + 1);
            }
        }
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("straight alpha"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            pass.set_pipeline(&self.straight_pipeline);
            pass.set_bind_group(0, &self.blended_group, &[]);
            pass.draw(0..4, 0..1);
        }
        self.queue.submit([encoder.finish()]);
        target
    }

    /// Sends a cover to the graphics card with smaller copies, so that it does not shimmer.
    fn upload(&self, cover: &RgbaImage) -> wgpu::BindGroup {
        let size = wgpu::Extent3d {
            width: cover.width(),
            height: cover.height(),
            depth_or_array_layers: 1,
        };
        let levels = size.max_mips(wgpu::TextureDimension::D2);
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("cover"),
            size,
            mip_level_count: levels,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let mut level_image = cover.clone();
        for level in 0..levels {
            if level > 0 {
                let (width, height) = level_image.dimensions();
                level_image = thumbnail(&level_image, (width / 2).max(1), (height / 2).max(1));
            }
            let (width, height) = level_image.dimensions();
            self.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    mip_level: level,
                    ..texture.as_image_copy()
                },
                &level_image,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(width * 4),
                    rows_per_image: None,
                },
                wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
            );
        }
        let view = texture.create_view(&Default::default());
        create_group(&self.device, &self.cover_layout, &view, &self.sampler)
    }
}

/// Lets a shader read a texture.
fn create_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    view: &wgpu::TextureView,
    sampler: &wgpu::Sampler,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("cover"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
        ],
    })
}

/// A card with a diagonal from the color to almost black, as in the prototype.
fn plain_card(color: [u8; 3]) -> RgbaImage {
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

fn instance(
    placement: &Placement,
    [red, green, blue]: [f32; 3],
    screen_height: f32,
) -> [f32; INSTANCE_FLOATS] {
    let (sin, cos) = placement.rotation.to_radians().sin_cos();
    [
        placement.x,
        placement.y,
        cos,
        sin,
        placement.scale,
        placement.brightness,
        placement.alpha,
        screen_height,
        red,
        green,
        blue,
        placement.selected,
    ]
}

/// Whether the row has to be drawn at another size than the one of the renderer that there is.
pub fn needs_renderer(current: Option<(u32, u32)>, wanted: (u32, u32)) -> bool {
    wanted.0 > 0 && wanted.1 > 0 && current != Some(wanted)
}

fn create_target(device: &wgpu::Device, size: wgpu::Extent3d) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("carousel"),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT
            | wgpu::TextureUsages::TEXTURE_BINDING
            | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    })
}

fn create_smooth_target(device: &wgpu::Device, size: wgpu::Extent3d) -> wgpu::TextureView {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("carousel before smoothing"),
        size,
        mip_level_count: 1,
        sample_count: SAMPLES,
        dimension: wgpu::TextureDimension::D2,
        format: FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    texture.create_view(&Default::default())
}

fn cover_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty,
        count: None,
    };
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("cover"),
        entries: &[
            entry(
                0,
                wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
            ),
            entry(
                1,
                wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
            ),
        ],
    })
}

/// Creates the pipeline that uses `<name>_vertex` and `<name>_fragment`.
fn create_pipeline(
    device: &wgpu::Device,
    shader: &wgpu::ShaderModule,
    name: &str,
    group: Option<&wgpu::BindGroupLayout>,
    buffers: &[Option<wgpu::VertexBufferLayout>],
    samples: u32,
) -> wgpu::RenderPipeline {
    let groups: Vec<_> = group.into_iter().map(Some).collect();
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some(name),
        bind_group_layouts: &groups,
        immediate_size: 0,
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(name),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some(&format!("{name}_vertex")),
            compilation_options: Default::default(),
            buffers,
        },
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleStrip,
            ..Default::default()
        },
        depth_stencil: None,
        multisample: wgpu::MultisampleState {
            count: samples,
            ..Default::default()
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some(&format!("{name}_fragment")),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: FORMAT,
                blend: (samples > 1).then_some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn another_size_needs_another_renderer() {
        let (small, large) = ((1920, 1080), (3840, 2160));
        assert!(needs_renderer(None, small));
        assert!(!needs_renderer(Some(small), small));
        assert!(needs_renderer(Some(small), large));
        // Minimized, a window has no size.
        assert!(!needs_renderer(Some(small), (0, 0)));
        assert!(!needs_renderer(None, (0, 0)));
    }
}
