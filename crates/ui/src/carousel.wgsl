// Covers of the Showcase and their shadows. Lengths are in % of the screen width.

const HALF = vec2f(11.5, 17.25);
const CORNER = 0.9;
// The same as `perspective` in CSS.
const CAMERA = 95.0;
const SHADOW_BLUR = 4.0;
const SHADOW_DOWN = vec2f(0.0, 1.6);
const SHADOW_ALPHA = 0.6;
const GLOW_BLUR = 9.0;
const GLOW_ALPHA = 0.533;

struct Cover {
    @location(0) center: vec2f,
    // Cosine and sine of the rotation.
    @location(1) turn: vec2f,
    // Scale, brightness, alpha and height of the screen.
    @location(2) look: vec4f,
    // Color of the game and how much of the glow is on.
    @location(3) glow: vec4f,
}

struct Corner {
    @builtin(position) position: vec4f,
    // Place inside the cover, from its center and before the scale.
    @location(0) local: vec2f,
    @location(1) brightness: f32,
    @location(2) alpha: f32,
    @location(3) glow: vec4f,
}

@group(0) @binding(0) var image: texture_2d<f32>;
@group(0) @binding(1) var image_sampler: sampler;

fn corner(cover: Cover, index: u32, half_size: vec2f, shift: vec2f) -> Corner {
    let side = vec2f(f32(index & 1u), f32(index >> 1u)) * 2.0 - 1.0;
    let local = side * half_size + shift;
    let place = local * cover.look.x;
    let x = cover.center.x + place.x * cover.turn.x;
    let y = cover.center.y + place.y;
    let z = -place.x * cover.turn.y;
    let w = (CAMERA - z) / CAMERA;
    var out: Corner;
    out.position = vec4f(x / 50.0, -2.0 * y / cover.look.w, 0.0, w);
    out.local = local;
    out.brightness = cover.look.y;
    out.alpha = cover.look.z;
    out.glow = cover.glow;
    return out;
}

// Distance to the edge of a cover with round corners, negative inside.
fn edge(local: vec2f) -> f32 {
    let from_corner = abs(local) - HALF + CORNER;
    return length(max(from_corner, vec2f(0.0))) + min(max(from_corner.x, from_corner.y), 0.0) - CORNER;
}

@vertex
fn cover_vertex(cover: Cover, @builtin(vertex_index) index: u32) -> Corner {
    return corner(cover, index, HALF, vec2f(0.0));
}

@fragment
fn cover_fragment(in: Corner) -> @location(0) vec4f {
    let color = textureSample(image, image_sampler, in.local / (2.0 * HALF) + 0.5);
    let distance = edge(in.local);
    let inside = clamp(0.5 - distance / fwidth(distance), 0.0, 1.0);
    let alpha = color.a * inside * in.alpha;
    return vec4f(color.rgb * in.brightness * alpha, alpha);
}

@vertex
fn shadow_vertex(cover: Cover, @builtin(vertex_index) index: u32) -> Corner {
    return corner(cover, index, HALF + SHADOW_BLUR, SHADOW_DOWN);
}

@fragment
fn shadow_fragment(in: Corner) -> @location(0) vec4f {
    let distance = edge(in.local - SHADOW_DOWN);
    let strength = 1.0 - smoothstep(-SHADOW_BLUR, SHADOW_BLUR, distance);
    return vec4f(0.0, 0.0, 0.0, SHADOW_ALPHA * strength * in.alpha);
}

@vertex
fn glow_vertex(cover: Cover, @builtin(vertex_index) index: u32) -> Corner {
    return corner(cover, index, HALF + GLOW_BLUR, vec2f(0.0));
}

@fragment
fn glow_fragment(in: Corner) -> @location(0) vec4f {
    let strength = 1.0 - smoothstep(-GLOW_BLUR, GLOW_BLUR, edge(in.local));
    let alpha = GLOW_ALPHA * strength * in.glow.a * in.alpha;
    return vec4f(in.glow.rgb * alpha, alpha);
}

// The finished drawing over the whole target, with the color divided by the alpha.
@vertex
fn straight_vertex(@builtin(vertex_index) index: u32) -> @builtin(position) vec4f {
    return vec4f(vec2f(f32(index & 1u), f32(index >> 1u)) * 2.0 - 1.0, 0.0, 1.0);
}

@fragment
fn straight_fragment(@builtin(position) position: vec4f) -> @location(0) vec4f {
    let color = textureLoad(image, vec2u(position.xy), 0);
    return vec4f(color.rgb / max(color.a, 1.0 / 255.0), color.a);
}
