// A black hole in flat blocks of terminal color, after ly's: a shadow, the light bent around it,
// and the disk crossing in front.

const BLOCKS: f32 = 80.0;   // across the screen's short side
const SHADOW: f32 = 0.24;   // the shadow's radius, in screen heights
const ROLL: f32 = 0.4;      // the disk's tilt on screen
const FLAT: f32 = 0.16;     // the disk's height for its width, seen from just above
const PALETTE: array<vec3<f32>, 10> = array<vec3<f32>, 10>(
    vec3<f32>(0, 0, 0),
    vec3<f32>(0.1, 0.02, 0.14),
    vec3<f32>(0.24, 0.05, 0.3),
    vec3<f32>(0.4, 0.11, 0.36),
    vec3<f32>(0.6, 0.25, 0.38),
    vec3<f32>(0.8, 0.4, 0.3),
    vec3<f32>(0.89, 0.58, 0.24),
    vec3<f32>(0.94, 0.75, 0.44),
    vec3<f32>(0.97, 0.89, 0.71),
    vec3<f32>(1.0, 0.96, 0.88),
);

fn streaks(r: f32) -> f32 {
    return 0.6 + 0.4 * lg_noise(vec2<f32>(r * 11.0 - lg.time * 0.2, 0.0));
}

// The disk at `f`, in disk space: brighter inside, and on the side coming towards us.
fn disk(f: vec2<f32>) -> f32 {
    let r = length(f);
    let body = smoothstep(1.2, 1.5, r) * smoothstep(3.4, 1.7, r);
    return body * 1.1 * pow(1.5 / r, 0.9) * streaks(r) * (1.0 - 0.45 * f.x / r);
}

fn shade(uv: vec2<f32>, px: vec2<f32>) -> vec4<f32> {
    let s = min(lg.screen.z, lg.screen.w);
    let size = s / BLOCKS;
    let block = floor(px / size);
    var p = ((block + 0.5) * size - lg.screen.xy - lg.screen.zw * 0.5) / s;
    p.y = -p.y;
    // Disk space: x along the disk, in shadow radii.
    let q = vec2<f32>(cos(ROLL) * p.x + sin(ROLL) * p.y, -sin(ROLL) * p.x + cos(ROLL) * p.y) / SHADOW;
    let rho = length(q);
    let up = q.y / rho;
    let f = vec2<f32>(q.x, q.y / FLAT);

    // Specks of far-off light.
    let speck = lg_hash(block);
    var light = select(0.0, 0.1, speck > 0.99 && rho > 1.0);

    // The disk's far side, bent up and over the shadow and thinly under it: brightest at the
    // shadow's edge, reaching furthest over the top.
    let reach = mix(0.2, 0.6, smoothstep(-0.6, 0.8, up));
    let halo = 1.1 * exp(-(rho - 1.0) / reach * 1.8) * smoothstep(reach * 1.6, reach * 0.6, rho - 1.0) * streaks(rho * 2.0) * (1.0 - 0.35 * q.x / rho);
    if rho > 1.0 { light = max(light, max(halo, disk(f) * step(0.0, q.y))); }

    // The near side, crossing in front of the shadow.
    if q.y < 0.0 || rho > 1.0 { light = max(light, disk(f) * step(q.y, 0.0)); }

    let i = clamp(pow(light * 0.85, 0.85) + (lg_hash(block + 31.0) - 0.5) * 0.08 * step(0.15, light), 0.0, 0.999);
    return vec4<f32>(PALETTE[u32(i * 10.0)], 1.0);
}
