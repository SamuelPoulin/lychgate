// A hexafoil: six compass circles inside a seventh, carved by old doorways to trap what waits outside.
fn line(d: f32, w: f32) -> f32 {
    return smoothstep(w, 0.0, abs(d));
}

fn shade(uv: vec2<f32>, px: vec2<f32>) -> vec4<f32> {
    let p = (px - lg.screen.xy - 0.5 * lg.screen.zw) / min(lg.screen.z, lg.screen.w);
    let r = 0.36;
    let w = 0.016 + 0.01 * lg.success;
    let inside = step(length(p), r + w);

    var light = line(length(p) - r, w) + 0.6 * line(length(p) - r * 1.1, w);
    for (var k = 0; k < 6; k++) {
        let a = f32(k) * 1.0471976 + 0.5235988;
        let woken = select(0.3, 1.0, lg.chars > f32(k));
        light += line(length(p - r * vec2<f32>(cos(a), sin(a))) - r, w) * inside * woken;
    }

    let breathe = 0.75 + 0.25 * sin(lg.time * 1.3);
    let i = light * breathe * (0.9 + 0.6 * lg.typing + 1.5 * lg.success) * (1.0 - 0.5 * lg.fail);
    let color = mix(vec3<f32>(1.0, 0.62, 0.25), vec3<f32>(1.0, 0.15, 0.05), lg.fail);
    return vec4<f32>(color * min(i, 1.5), clamp(i, 0.0, 1.0));
}
