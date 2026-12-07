// Paints the finished canvas at the backdrop slot inside Rune's pass.

struct Place { rect: vec4<f32>, viewport: vec2<f32>, encoded: f32, _pad: f32 }
@group(0) @binding(0) var canvas: texture_2d<f32>;
@group(0) @binding(1) var linear: sampler;
@group(0) @binding(2) var<uniform> place: Place;

struct Out { @builtin(position) position: vec4<f32>, @location(0) uv: vec2<f32> }

@vertex
fn vs(@builtin(vertex_index) i: u32) -> Out {
    let corner = vec2<f32>(f32(i & 1u), f32(i >> 1u));
    let at = (place.rect.xy + corner * place.rect.zw) / place.viewport * 2.0 - 1.0;
    return Out(vec4<f32>(at.x, -at.y, 0.0, 1.0), corner);
}

fn decode(c: vec3<f32>) -> vec3<f32> {
    return select(pow((c + 0.055) / 1.055, vec3<f32>(2.4)), c / 12.92, c <= vec3<f32>(0.04045));
}

@fragment
fn fs(v: Out) -> @location(0) vec4<f32> {
    let c = textureSampleLevel(canvas, linear, v.uv, 0.0).rgb;
    return vec4<f32>(select(decode(c), c, place.encoded > 0.5), 1.0);
}
