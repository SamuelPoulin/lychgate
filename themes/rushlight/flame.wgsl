// One small flame under the form, lighting the dark around it.
fn shade(uv: vec2<f32>, px: vec2<f32>) -> vec4<f32> {
    let s = min(lg.screen.z, lg.screen.w);
    let base = lg.screen.xy + lg.screen.zw * vec2<f32>(0.5, 0.86);
    let height = 0.13 * s;
    let t = lg.time;

    // Flame space: y from 0 at the wick to 1 at the tip, x in flame heights.
    var p = (px - base) / height;
    p.y = -p.y;
    // It sways a little; typing makes it lean and gutter.
    let unrest = 0.03 + 0.12 * lg.typing;
    let sway = (lg_noise(vec2<f32>(t * 1.3, 0.0)) - 0.5) * unrest * 2.0 + sin(t * 9.0) * 0.04 * lg.typing;
    p.x -= sway * p.y * p.y + (lg_noise(vec2<f32>(p.y * 3.0, t * 5.0)) - 0.5) * 0.08 * p.y;

    let y = clamp(p.y, 0.0, 1.0);
    let width = 0.22 * sin(3.14159 * pow(y, 0.55)) * (1.0 - 0.3 * y);
    let inside = smoothstep(width, width * 0.35, abs(p.x)) * step(0.0, p.y) * smoothstep(1.0, 0.85, p.y);
    let core = smoothstep(width * 0.55, 0.0, abs(p.x)) * smoothstep(0.55, 0.1, p.y) * step(0.0, p.y);

    var color = mix(vec3<f32>(0.85, 0.25, 0.05), vec3<f32>(1.0, 0.65, 0.2), smoothstep(0.9, 0.2, y)) * inside;
    color = mix(color, vec3<f32>(1.0, 0.95, 0.8), core);

    // Warm light falling off around the flame, breathing with it.
    let d = length((px - base - vec2<f32>(0.0, -0.4 * height)) / s);
    let breathe = 0.9 + 0.1 * lg_noise(vec2<f32>(t * 3.0, 7.0));
    // The room it lights: rough plaster, only visible where the light reaches.
    let wall = 0.55 + 0.45 * lg_fbm(px / (s * 0.08));
    color += vec3<f32>(1.0, 0.55, 0.2) * exp(-d * 3.2) * 0.9 * breathe * wall;

    // The wick.
    let wick = step(abs(p.x), 0.015) * step(-0.12, p.y) * step(p.y, 0.05);
    color = mix(color, vec3<f32>(0.05, 0.03, 0.02), wick);
    return vec4<f32>(color, 1.0);
}
