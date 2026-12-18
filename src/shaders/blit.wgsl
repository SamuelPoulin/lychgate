// Paints the finished canvas at the backdrop slot inside Rune's pass, cut to the slot's rounded
// corners as Rune cuts its own boxes, over what Rune drew there before it.

// `radii`: the slot's corners in device pixels, top left, top right, bottom right, bottom left.
struct Place { rect: vec4<f32>, viewport: vec2<f32>, encoded: f32, _pad: f32, radii: vec4<f32> }
@group(0) @binding(0) var canvas: texture_2d<f32>;
@group(0) @binding(1) var linear: sampler;
@group(0) @binding(2) var<uniform> place: Place;

struct Out { @builtin(position) position: vec4<f32>, @location(0) uv: vec2<f32> }

@vertex
fn vs(@builtin(vertex_index) i: u32) -> Out {
    // A pixel past the rect on every side, for the edges' antialiasing.
    let corner = vec2<f32>(f32(i & 1u), f32(i >> 1u));
    let px = place.rect.xy - 1.0 + corner * (place.rect.zw + 2.0);
    let at = px / place.viewport * 2.0 - 1.0;
    return Out(vec4<f32>(at.x, -at.y, 0.0, 1.0), (px - place.rect.xy) / place.rect.zw);
}

// Distance from `p` (from the rect's centre) to the rect's rounded edge, negative inside: Rune's
// `sd_rounded`, so the corners meet a border Rune draws along them.
fn rounded(p: vec2<f32>, half: vec2<f32>, radii: vec4<f32>) -> f32 {
    let side = select(radii.xw, radii.yz, p.x > 0.0);
    let r = clamp(select(side.x, side.y, p.y > 0.0), 0.0, min(half.x, half.y));
    let q = abs(p) - half + vec2<f32>(r);
    return min(max(q.x, q.y), 0.0) + length(max(q, vec2<f32>(0.0))) - r;
}

fn decode(c: vec3<f32>) -> vec3<f32> {
    return select(pow((c + 0.055) / 1.055, vec3<f32>(2.4)), c / 12.92, c <= vec3<f32>(0.04045));
}

@fragment
fn fs(v: Out) -> @location(0) vec4<f32> {
    let c = textureSampleLevel(canvas, linear, clamp(v.uv, vec2<f32>(0.0), vec2<f32>(1.0)), 0.0).rgb;
    let half = place.rect.zw * 0.5;
    let covered = clamp(0.5 - rounded(v.position.xy - place.rect.xy - half, half, place.radii), 0.0, 1.0);
    // Premultiplied, as the pipeline blends.
    return vec4<f32>(select(decode(c), c, place.encoded > 0.5), 1.0) * covered;
}
