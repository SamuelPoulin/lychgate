// On success: the screen burns away in blocks with glowing edges.
fn shade(uv: vec2<f32>, px: vec2<f32>) -> vec4<f32> {
    let cell = floor(px / (6.0 * lg.scale));
    let n = lg_noise(cell / 14.0) * 0.85 + lg_hash(cell) * 0.15;
    let t = lg.success * 1.15;
    if n < t - 0.035 { return vec4<f32>(lg.background.rgb, 1.0); }
    if n < t { return vec4<f32>(lg.accent.rgb, 0.7); }
    return vec4<f32>(0.0);
}
