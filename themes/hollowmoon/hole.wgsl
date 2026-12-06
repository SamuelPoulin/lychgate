// Hagstone's black hole, faked flat: the shadow, the disk, its far side arched over the top and
// the stars pushed out around the edge, drawn without following any light.

const DISK_IN: f32 = 3.0;
const DISK_OUT: f32 = 14.0;
// The shadow's radius on screen, and the disk's flattening seen from just above it.
const SHADOW: f32 = 0.15;
const FLAT: f32 = 0.12;

fn ember(x: f32) -> vec3<f32> {
    let c = clamp(x, 0.0, 1.0);
    return clamp(vec3<f32>(c * 2.4, c * c * 1.7, pow(c, 4.0) * 1.6), vec3<f32>(0.0), vec3<f32>(1.0));
}

fn rotate(p: vec2<f32>, a: f32) -> vec2<f32> {
    let c = cos(a);
    let s = sin(a);
    return vec2<f32>(c * p.x - s * p.y, s * p.x + c * p.y);
}

// The disk at `at` (in Schwarzschild radii, x towards us on the left): rgb, and opacity.
fn disk(at: vec2<f32>, feed: f32) -> vec4<f32> {
    let r = length(at);
    if r < DISK_IN || r > DISK_OUT { return vec4<f32>(0.0); }
    let q = rotate(at, lg.time * 0.9 * pow(r, -1.5) * (1.0 + feed));
    // Streaks: the noise changes fast across the disk and slowly around it.
    let gas = lg_fbm(q / r * 1.5 + vec2<f32>(r * 2.5, 0.0)) * (0.6 + 0.6 * lg_noise(vec2<f32>(r * 5.0, 3.0)));
    let edges = smoothstep(DISK_IN, DISK_IN + 0.4, r) * smoothstep(DISK_OUT, DISK_IN + 3.0, r);
    let coming = 0.5 - 0.5 * at.x / r;
    let heat = pow(DISK_IN / r, 1.2) * (0.3 + 1.4 * coming * coming) * (1.0 + feed);
    return vec4<f32>(ember(heat * (0.6 + gas)) * (0.8 + 1.5 * heat), edges * smoothstep(0.2, 0.75, gas));
}

fn stars(p: vec2<f32>) -> vec3<f32> {
    let sky = p * 140.0;
    let cell = floor(sky);
    let at = cell + 0.25 + 0.5 * vec2<f32>(lg_hash(cell + 7.0), lg_hash(cell + 13.0));
    let bright = pow(lg_hash(cell), 24.0) * smoothstep(0.18, 0.0, length(sky - at));
    let mist = pow(lg_fbm(sky * 0.03), 3.0) * 0.12;
    return vec3<f32>(1.0, 0.9, 0.8) * bright * 2.0 + vec3<f32>(0.45, 0.25, 0.3) * mist;
}

fn over(below: vec3<f32>, c: vec4<f32>) -> vec3<f32> {
    return mix(below, c.rgb, c.a);
}

fn shade(uv: vec2<f32>, px: vec2<f32>) -> vec4<f32> {
    let t = lg.time;
    let s = min(lg.screen.z, lg.screen.w);
    var p = (px - lg.screen.xy - lg.screen.zw * vec2<f32>(0.5, 0.47)) / s;
    p.y = -p.y;
    p += (vec2<f32>(lg_noise(vec2<f32>(t * 40.0, 1.0)), lg_noise(vec2<f32>(t * 40.0, 9.0))) - 0.5) * 0.05 * lg.fail;
    // A success falls in: everything swells.
    p /= 1.0 + 6.0 * lg.success * lg.success;
    let feed = 0.35 * lg.typing + 0.04 * min(lg.chars, 16.0);

    let rho = length(p);
    let up = p.y / max(rho, 1e-4);
    let inside = rho < SHADOW;

    // Stars pushed out of the way, as through a lens.
    let ring = SHADOW * 1.3;
    var color = select(stars(p * (1.0 - ring * ring / max(rho * rho, 1e-4))), vec3<f32>(0.0), inside);

    // The far side of the disk, bent over the top, and a thinner image of its underside below.
    if !inside {
        // Wider at the sides, where it meets the near side like a hat's brim.
        let k = (rho - SHADOW * 1.04) / (SHADOW * 1.1 * (1.0 + 1.2 * (1.0 - abs(up))));
        let arc = disk(vec2<f32>(p.x, abs(p.y)) / rho * mix(DISK_IN, DISK_OUT, k), feed);
        color = over(color, vec4<f32>(arc.rgb, arc.a * smoothstep(-0.3, 0.7, up)));
        let under = disk(vec2<f32>(p.x, -abs(p.y)) / rho * mix(DISK_IN, DISK_OUT, k * 3.5), feed);
        color = over(color, vec4<f32>(under.rgb, under.a * smoothstep(0.3, -0.7, up) * 0.7));
    }

    // The light that skims the shadow.
    color += ember(0.8) * smoothstep(0.004, 0.0, abs(rho - SHADOW * 1.02)) * 0.8;

    // The near side, flat across the middle and in front of the shadow.
    let flat = vec2<f32>(p.x, p.y / FLAT);
    if !inside || p.y < 0.0 {
        let near = disk(flat * (DISK_IN / (SHADOW * 1.15)), feed);
        color = over(color, near);
    }

    let hurt = dot(color, vec3<f32>(0.3, 0.5, 0.2));
    color = mix(color, lg.error.rgb * hurt * 3.0, lg.fail);
    return vec4<f32>((1.0 - exp(-color * 1.4)) * (1.0 - smoothstep(0.65, 1.0, lg.success)), 1.0);
}
