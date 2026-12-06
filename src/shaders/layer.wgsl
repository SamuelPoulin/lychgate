// Runs a layer's `shade` over the canvas and blends it over the layers below.

struct LgVertex {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

@vertex
fn lg_vs(@builtin(vertex_index) i: u32) -> LgVertex {
    let c = vec2<f32>(f32(i & 1u), f32(i >> 1u));
    return LgVertex(vec4<f32>(c.x * 2.0 - 1.0, 1.0 - c.y * 2.0, 0.0, 1.0), c);
}

@fragment
fn lg_fs(v: LgVertex) -> @location(0) vec4<f32> {
    let c = shade(v.uv, v.uv * lg.resolution);
    let b = below(v.uv);
    return vec4<f32>(mix(b.rgb, c.rgb, clamp(c.a, 0.0, 1.0) * lg.opacity), 1.0);
}
