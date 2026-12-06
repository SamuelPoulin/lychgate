// On success: the picture collapses to a line, then a point, like an old tube.
fn shade(uv: vec2<f32>, px: vec2<f32>) -> vec4<f32> {
    let s = lg.success;
    let h = max(1.0 - s / 0.55, 0.004);
    let w = clamp(1.0 - (s - 0.55) / 0.4, 0.0, 1.0);
    let q = (uv - 0.5) / vec2<f32>(w, h) + 0.5;
    if w < 0.003 || any(q < vec2<f32>(0.0)) || any(q > vec2<f32>(1.0)) { return vec4<f32>(lg.background.rgb, 1.0); }
    return vec4<f32>(mix(below(q).rgb * (1.0 + s), vec3<f32>(1.0), smoothstep(0.45, 0.75, s)), 1.0);
}
