// Warm steam rising over the picture, thicker as you type, and a shade behind the form.
fn shade(uv: vec2<f32>, px: vec2<f32>) -> vec4<f32> {
    let p = px / min(lg.screen.z, lg.screen.w);
    let steam = smoothstep(0.45, 0.9, lg_fbm(p * 3.0 + vec2<f32>(lg.time * 0.02, lg.time * 0.06)));
    let form = (px - lg.screen.xy) / lg.screen.zw - 0.5;
    let shadow = 0.55 * smoothstep(0.45, 0.1, length(form * vec2<f32>(1.3, 1.0)));
    let c = below(uv).rgb * (1.0 - shadow) + vec3<f32>(1.0, 0.95, 0.88) * steam * (0.18 + 0.15 * lg.typing);
    return vec4<f32>(c, 1.0);
}
