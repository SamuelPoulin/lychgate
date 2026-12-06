// On a wrong password: torn, color-split bands.
fn shade(uv: vec2<f32>, px: vec2<f32>) -> vec4<f32> {
    let k = lg.fail * lg.fail;
    let tick = floor(lg.time * 24.0);
    let height = lg.scale * (4.0 + 28.0 * lg_hash(vec2<f32>(tick, 3.0)));
    let band = floor(px.y / height);
    let h = lg_hash(vec2<f32>(band, tick));
    let shift = select(0.0, (lg_hash(vec2<f32>(band, tick + 31.0)) - 0.5) * 0.15 * k, h > 0.55);
    let split = vec2<f32>(0.01 * k, 0.0);
    let p = uv + vec2<f32>(shift, 0.0);
    let c = vec3<f32>(below(p + split).r, below(p).g, below(p - split).b);
    return vec4<f32>(mix(c, lg.error.rgb, select(0.15, 0.7, h > 0.94) * k), 1.0);
}
