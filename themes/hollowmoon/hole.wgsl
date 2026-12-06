// A black hole in big, flat blocks of color, after ly's: a tilted ring of gas around a hollow,
// its far side lifted over the top.

const BLOCKS: f32 = 90.0;   // across the screen's short side
const HOLLOW: f32 = 0.25;   // the hollow's radius, in screen heights
const ROLL: f32 = -0.35;    // the ring's tilt on screen
const FLAT: f32 = 0.35;     // how flat the ring looks from here
const PALETTE: array<vec3<f32>, 8> = array<vec3<f32>, 8>(
    vec3<f32>(0.09, 0.06, 0.08),
    vec3<f32>(0.24, 0.07, 0.20),
    vec3<f32>(0.42, 0.18, 0.30),
    vec3<f32>(0.58, 0.32, 0.26),
    vec3<f32>(0.80, 0.52, 0.12),
    vec3<f32>(0.93, 0.78, 0.36),
    vec3<f32>(1.00, 0.95, 0.74),
    vec3<f32>(1.00, 1.00, 1.00),
);

// How bright the gas is at `r` from the hole and angle `a`, its inner edge at `inner`: 0..1.
fn gas(r: f32, a: f32, inner: f32, width: f32) -> f32 {
    let spin = a + lg.time * 0.06;
    let ragged = lg_noise(vec2<f32>(4.0 * cos(spin), 4.0 * sin(spin)) + r * 3.0);
    let x = (r - inner) / width;
    let body = smoothstep(0.0, 0.08, x) * (1.0 - smoothstep(0.3, 1.0, x + 0.35 * (ragged - 0.5)));
    // Brighter on the side turning towards us.
    let towards = 0.65 - 0.35 * cos(a);
    return body * (1.25 - 0.6 * x) * towards * (0.75 + 0.5 * ragged);
}

fn shade(uv: vec2<f32>, px: vec2<f32>) -> vec4<f32> {
    let s = min(lg.screen.z, lg.screen.w);
    let size = s / BLOCKS;
    let block = floor(px / size);
    var p = ((block + 0.5) * size - lg.screen.xy - lg.screen.zw * vec2<f32>(0.5, 0.47)) / s;
    p.y = -p.y;
    let q = vec2<f32>(cos(ROLL) * p.x - sin(ROLL) * p.y, sin(ROLL) * p.x + cos(ROLL) * p.y) / HOLLOW;
    let rho = length(q);

    // Faint specks on the dark.
    var light = select(0.0, 0.13, lg_hash(block) > 0.985);
    if rho > 1.0 {
        // The far side of the ring, lifted over the top.
        light = max(light, gas(rho, atan2(q.y, -q.x), 1.02, 0.7) * smoothstep(-0.5, 0.4, q.y / rho));
    }
    let flat = vec2<f32>(q.x, q.y / FLAT);
    if rho > 1.0 || q.y < 0.0 {
        // The near side, crossing in front of the hollow.
        light = max(light, gas(length(flat), atan2(flat.y, -flat.x), 1.3, 1.7));
    }

    let i = clamp(light + (lg_hash(block + 31.0) - 0.5) * 0.12, 0.0, 0.999);
    var color = PALETTE[u32(i * 8.0)];
    // Lilac where light skims the hollow.
    if abs(rho - 1.0) < 0.03 && light < 0.5 { color = vec3<f32>(0.66, 0.55, 0.85); }
    if rho < 1.0 && light < 0.13 { color = PALETTE[0] * 0.8; }
    return vec4<f32>(color, 1.0);
}
