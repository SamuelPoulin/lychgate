// Smoke lit from below by a flickering candle. Brightens as you type, bleeds red on a failure.
fn shade(canvas_uv: vec2<f32>, px: vec2<f32>) -> vec4<f32> {
    // Laid out on the form's monitor.
    let uv = (px - lg.screen.xy) / lg.screen.zw;
    let aspect = lg.screen.z / lg.screen.w;
    let p = vec2<f32>((uv.x - 0.5) * aspect, uv.y);
    let t = lg.time;

    let warp = vec2<f32>(lg_fbm(p * 3.0 + vec2<f32>(0.0, t * 0.15)), lg_fbm(p * 3.0 + vec2<f32>(5.2, t * 0.12)));
    let n = lg_fbm(p * 2.5 + warp * 1.8 + vec2<f32>(0.0, t * 0.25));

    let flicker = 0.85 + 0.15 * lg_noise(vec2<f32>(t * 7.0, 0.0)) + lg.typing * 0.3;
    let glow = exp(-length(vec2<f32>(p.x, (1.0 - uv.y) * 1.2)) * 1.6) * flicker;
    let smoke = smoothstep(0.3, 0.85, n) * (0.5 + glow);

    var c = vec3<f32>(1.0, 0.55, 0.2) * smoke * 1.2 + vec3<f32>(1.0, 0.6, 0.25) * glow * 0.4;
    c = mix(c, vec3<f32>(c.r * 1.6 + 0.15, c.g * 0.25, c.b * 0.2), lg.fail);
    c += vec3<f32>(1.0, 0.8, 0.5) * lg.success * 0.3 * (1.0 - uv.y);
    // Thin the smoke around the ward so it and the form read clearly.
    c *= mix(0.2, 1.0, smoothstep(0.2, 0.6, length((uv - 0.5) * vec2<f32>(aspect, 1.0))));
    return vec4<f32>(c, 1.0);
}
