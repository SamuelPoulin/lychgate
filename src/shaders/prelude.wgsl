// What every layer's shader can use. Theme shaders define:
//
//     fn shade(uv: vec2<f32>, px: vec2<f32>) -> vec4<f32>
//
// called for each pixel: uv is 0..1 from the top-left, px the same in pixels. Return straight
// alpha in sRGB: layers blend in sRGB, as Shadertoy-style shaders expect. This is theme format
// version 1.
//
// A shader's `override` constants are its theme's settings, set in /etc/lychgate/config.toml
// under `[params.<theme>]`.

struct Lychgate {
    field: vec4<f32>,      // the password field in pixels: x, y, width, height
    screen: vec4<f32>,     // the form's monitor in pixels (the whole canvas with one monitor)
    background: vec4<f32>, // the theme's [ui] colors
    text: vec4<f32>,
    muted: vec4<f32>,
    accent: vec4<f32>,
    panel: vec4<f32>,
    error: vec4<f32>,
    resolution: vec2<f32>, // canvas size in pixels
    time: f32,             // seconds the screen has been live
    scale: f32,            // pixels per point
    typing: f32,           // 1 on each keystroke, fading to 0
    since_key: f32,        // seconds since the last keystroke
    fail: f32,             // 1 on a wrong password, fading to 0
    success: f32,          // 0 to 1 after a login succeeds
    chars: f32,            // characters in the password field
    opacity: f32,          // this layer's opacity
    _pad: vec2<f32>,
}

struct LgSource {
    uv_scale: vec2<f32>,   // the layer's fit, around the centre
    frame: u32,            // the GIF frame showing now
    present: u32,          // 1 when the layer has a source
}

@group(0) @binding(0) var<uniform> lg: Lychgate;
@group(0) @binding(1) var lg_below: texture_2d<f32>;
@group(0) @binding(2) var lg_sampler: sampler;
@group(1) @binding(0) var lg_src: texture_2d_array<f32>;
@group(1) @binding(1) var<uniform> lg_source: LgSource;

// What the layers below drew, at uv.
fn below(uv: vec2<f32>) -> vec4<f32> {
    return textureSampleLevel(lg_below, lg_sampler, uv, 0.0);
}

// The layer's source picture at uv, fitted; transparent outside it or without one. `lod` picks
// a mipmap: each step up averages twice as many pixels across.
fn src_lod(uv: vec2<f32>, lod: f32) -> vec4<f32> {
    let s = (uv - 0.5) * lg_source.uv_scale + 0.5;
    if lg_source.present == 0u || any(s < vec2<f32>(0.0)) || any(s > vec2<f32>(1.0)) { return vec4<f32>(0.0); }
    return textureSampleLevel(lg_src, lg_sampler, s, lg_source.frame, lod);
}

fn src(uv: vec2<f32>) -> vec4<f32> {
    return src_lod(uv, 0.0);
}

// A random 0..1 per integer cell (PCG, exact on every GPU).
fn lg_hash_cell(i: vec2<i32>) -> f32 {
    var h = bitcast<u32>(i.x) * 747796405u + bitcast<u32>(i.y) * 2891336453u + 1u;
    h = ((h >> ((h >> 28u) + 4u)) ^ h) * 277803737u;
    return f32((h >> 22u) ^ h) / 4294967295.0;
}

fn lg_hash(p: vec2<f32>) -> f32 {
    return lg_hash_cell(vec2<i32>(floor(p)));
}

// Value noise, 0..1.
fn lg_noise(p: vec2<f32>) -> f32 {
    let i = vec2<i32>(floor(p));
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let a = lg_hash_cell(i);
    let b = lg_hash_cell(i + vec2<i32>(1, 0));
    let c = lg_hash_cell(i + vec2<i32>(0, 1));
    let d = lg_hash_cell(i + vec2<i32>(1, 1));
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

// Five octaves of noise, 0..1.
fn lg_fbm(p: vec2<f32>) -> f32 {
    var v = 0.0;
    var a = 0.5;
    var q = p;
    for (var i = 0; i < 5; i++) {
        v += a * lg_noise(q);
        q = q * 2.03 + vec2<f32>(17.0, 9.0);
        a *= 0.5;
    }
    return v / 0.97;
}
