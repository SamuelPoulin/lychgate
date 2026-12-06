// The built-in "ascii" shader: the source, or the layers below, redrawn as characters.

struct Ascii {
    cell: vec2<f32>,      // cell size in pixels
    glyphs: u32,          // charset length; the edge glyphs | / - \ follow it in the atlas
    mode: u32,            // 0 source colors, 1 one color, 2 palette
    edges: u32,
    palette_len: u32,
    below_src: u32,       // 1: read the layers below instead of the source
    under: f32,           // how much of the layers below shows between characters
    color: vec4<f32>,
    palette: array<vec4<f32>, 8>,
}

@group(1) @binding(2) var atlas: texture_2d<f32>;
@group(1) @binding(3) var<uniform> ascii: Ascii;

// A cell's color: from the source, averaged through its mipmaps; or from four taps below.
fn cell_color(cell: vec2<f32>) -> vec4<f32> {
    let center = (cell + 0.5) * ascii.cell / lg.resolution;
    if ascii.below_src == 1u {
        let d = ascii.cell * 0.25 / lg.resolution;
        return (below(center - d) + below(center + d) + below(center + vec2<f32>(d.x, -d.y)) + below(center + vec2<f32>(-d.x, d.y))) * 0.25;
    }
    let texels = vec2<f32>(textureDimensions(lg_src, 0)) * lg_source.uv_scale / lg.resolution * ascii.cell;
    return src_lod(center, log2(max(max(texels.x, texels.y), 1.0)));
}

fn luma(c: vec4<f32>) -> f32 {
    return dot(c.rgb, vec3<f32>(0.299, 0.587, 0.114)) * c.a;
}

fn palette_at(l: f32) -> vec3<f32> {
    let x = clamp(l, 0.0, 1.0) * f32(ascii.palette_len - 1u);
    let i = u32(floor(x));
    return mix(ascii.palette[i].rgb, ascii.palette[min(i + 1u, ascii.palette_len - 1u)].rgb, fract(x));
}

// An edge glyph where brightness changes sharply across the cell's neighbours.
fn edge_glyph(cell: vec2<f32>, glyph: u32) -> u32 {
    let tl = luma(cell_color(cell + vec2<f32>(-1.0, -1.0)));
    let t = luma(cell_color(cell + vec2<f32>(0.0, -1.0)));
    let tr = luma(cell_color(cell + vec2<f32>(1.0, -1.0)));
    let ml = luma(cell_color(cell + vec2<f32>(-1.0, 0.0)));
    let mr = luma(cell_color(cell + vec2<f32>(1.0, 0.0)));
    let bl = luma(cell_color(cell + vec2<f32>(-1.0, 1.0)));
    let b = luma(cell_color(cell + vec2<f32>(0.0, 1.0)));
    let br = luma(cell_color(cell + vec2<f32>(1.0, 1.0)));
    let gx = (tr + 2.0 * mr + br) - (tl + 2.0 * ml + bl);
    let gy = (bl + 2.0 * b + br) - (tl + 2.0 * t + tr);
    if length(vec2<f32>(gx, gy)) < 0.6 { return glyph; }
    // The gradient's angle folded to 0..pi; the edge runs across it.
    let a = (atan2(gy, gx) + 3.14159265) % 3.14159265;
    return ascii.glyphs + u32(round(a / 0.78539816)) % 4u;
}

fn shade(uv: vec2<f32>, px: vec2<f32>) -> vec4<f32> {
    let cell = floor(px / ascii.cell);
    let local = px - cell * ascii.cell;
    let c = cell_color(cell);
    let l = luma(c);
    var glyph = min(u32(l * f32(ascii.glyphs)), ascii.glyphs - 1u);
    if ascii.edges == 1u && l > 0.05 { glyph = edge_glyph(cell, glyph); }
    let coverage = textureLoad(atlas, vec2<i32>(i32(glyph) * i32(ascii.cell.x) + i32(local.x), i32(local.y)), 0).r;

    // The cell's hue at full brightness, dimmed a little in dark cells.
    var rgb = c.rgb / max(max(c.r, c.g), max(c.b, 0.0001)) * (0.55 + 0.45 * sqrt(l));
    if ascii.mode == 1u { rgb = ascii.color.rgb; }
    if ascii.mode == 2u { rgb = palette_at(l); }
    let a = clamp(coverage * min(c.a * 4.0, 1.0), 0.0, 1.0);
    return vec4<f32>(mix(below(uv).rgb * ascii.under, rgb, a), 1.0);
}
