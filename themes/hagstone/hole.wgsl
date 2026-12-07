// A black hole, ray traced: each pixel's light is followed back around the hole, so the disk's
// far side bends up over it and the stars smear around its edge. Lengths are in Schwarzschild
// radii: the horizon is at 1, the disk's inner edge at 3.

const STEPS: i32 = 400;
const DISK_IN: f32 = 3.0;
const DISK_OUT: f32 = 14.0;
// Settings, from `[params.hagstone]` in /etc/lychgate/config.toml. ROLL turns the picture on
// screen; TILT is how far above the disk we look from, both in radians.
override ROLL: f32 = -0.35;
override TILT: f32 = 0.1;

// Embers to white.
fn ember(x: f32) -> vec3<f32> {
    let c = clamp(x, 0.0, 1.0);
    return clamp(vec3<f32>(c * 2.4, c * c * 1.7, pow(c, 4.0) * 1.6), vec3<f32>(0.0), vec3<f32>(1.0));
}

fn rotate(p: vec2<f32>, a: f32) -> vec2<f32> {
    let c = cos(a);
    let s = sin(a);
    return vec2<f32>(c * p.x - s * p.y, s * p.x + c * p.y);
}

// What the disk gives off where a ray crosses it at `hit`, heading `dir`: rgb, and opacity.
fn disk(hit: vec3<f32>, dir: vec3<f32>, t: f32) -> vec4<f32> {
    let r = length(hit.xz);
    if r < DISK_IN || r > DISK_OUT { return vec4<f32>(0.0); }

    // Keplerian: the inner disk turns faster. Broad rings, slowly smeared around.
    let q = rotate(hit.xz, t * 0.9 * pow(r, -1.5));
    let gas = 0.6 * lg_noise(vec2<f32>(r * 2.2, 0.5)) + 0.4 * lg_noise(q * 0.7 + vec2<f32>(r, 0.0));
    let edges = smoothstep(DISK_IN, DISK_IN + 0.4, r) * smoothstep(DISK_OUT, DISK_IN + 3.0, r);
    let density = edges * (0.45 + 0.55 * gas);

    // Hotter inside; brighter where the gas comes at us, dimmer as its light climbs out.
    let v = sqrt(0.5 / (r - 1.0));
    let along = dot(normalize(vec3<f32>(-hit.z, 0.0, hit.x)), dir);
    let g = sqrt(1.0 - v * v) / (1.0 + v * along) * sqrt(1.0 - 1.0 / r);
    let heat = pow(DISK_IN / r, 1.2) * (0.3 + 0.7 * g * g);
    return vec4<f32>(ember(heat * (0.6 + gas)) * (0.8 + 1.5 * heat), min(density * 1.5, 1.0));
}

fn stars(dir: vec3<f32>) -> vec3<f32> {
    let sphere = vec2<f32>(atan2(dir.z, dir.x), asin(clamp(dir.y, -1.0, 1.0))) * 45.0;
    let cell = floor(sphere);
    let at = cell + 0.25 + 0.5 * vec2<f32>(lg_hash(cell + 7.0), lg_hash(cell + 13.0));
    let bright = step(0.95, lg_hash(cell)) * smoothstep(0.22, 0.05, length(sphere - at));
    return vec3<f32>(1.0, 0.9, 0.8) * bright * 0.3;
}

fn shade(uv: vec2<f32>, px: vec2<f32>) -> vec4<f32> {
    let t = lg.time;
    let s = min(lg.screen.z, lg.screen.w);
    // Centered a little high, so the disk passes between the clock and the form.
    var view = (px - lg.screen.xy - lg.screen.zw * vec2<f32>(0.5, 0.47)) / s;
    view.y = -view.y;
    // Tilted, so the disk rises past the form instead of running through the host name.
    view = rotate(view, -ROLL);

    // Just above the disk, drifting a little. A success spirals in, gathering speed, the view
    // widening until the shadow closes over it.
    // lg.success eases in and out; undo that to accelerate the whole way down.
    let falling = 0.5 - sin(asin(1.0 - 2.0 * lg.success) / 3.0);
    let fall = pow(falling, 2.5);
    let distance = 22.0 * pow(2.0 / 22.0, fall);
    let around = 0.8 * fall;
    let tilt = TILT + 0.02 * sin(t * 0.11) + 0.08 * fall;
    let eye = vec3<f32>(sin(around) * cos(tilt), sin(tilt), -cos(around) * cos(tilt)) * distance;
    let forward = normalize(-eye);
    let right = normalize(cross(vec3<f32>(0.0, 1.0, 0.0), forward));
    let up = cross(forward, right);

    var pos = eye;
    var vel = normalize(forward * mix(1.25, 0.8, fall) + right * view.x + up * view.y);
    // Light bends as if pulled by 1.5 h² / r⁵, which traces exactly Schwarzschild's null orbits.
    let h = cross(pos, vel);
    let h2 = dot(h, h);

    var color = vec3<f32>(0.0);
    var cover = 0.0;
    var escaped = false;
    for (var i = 0; i < STEPS; i++) {
        let r2 = dot(pos, pos);
        if r2 < 1.0 { break; }
        if r2 > 900.0 && dot(pos, vel) > 0.0 { escaped = true; break; }
        let step = 0.06 * sqrt(r2);
        let before = pos;
        vel += -1.5 * h2 * pos / pow(r2, 2.5) * step;
        pos += vel * step;
        if before.y * pos.y < 0.0 {
            let hit = mix(before, pos, before.y / (before.y - pos.y));
            let d = disk(hit, normalize(vel), t);
            color += (1.0 - cover) * d.rgb * d.a;
            cover += (1.0 - cover) * d.a;
            if cover > 0.98 { break; }
        }
    }
    if escaped { color += (1.0 - cover) * stars(normalize(vel)); }

    // A wrong password dims it for a moment.
    color *= (1.0 - 0.6 * lg.fail) * (1.0 - smoothstep(0.85, 1.0, falling));
    return vec4<f32>(1.0 - exp(-color * 2.2), 1.0);
}
