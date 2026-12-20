// Ducks: grades the GIF for the ASCII layer above it, the way Hagstone's shader draws for its
// own. Flat cel shading would come out as slabs of one glyph, so the shading inside each shape
// is pulled out into ramps, dark ink lines become empty cells, and only highlights (eyes,
// towels, splashes) are bright enough for the densest glyphs.

// Settings, from `[params.gif-ascii]` in /etc/lychgate/config.toml.
override BLACK: f32 = 0.07;    // brightness that becomes empty space
override WHITE: f32 = 1.14;    // brightness that becomes the densest glyph
override RELIEF: f32 = 1.6;    // how much shading inside shapes is pulled out
override INK: f32 = 0.65;      // how much dark lines cut through
override SATURATE: f32 = 1.8;
// Blur sizes in points on screen, whatever the GIF's resolution: FINE for the colour each
// cell takes, WIDE for the surroundings it is compared against.
override FINE: f32 = 3.75;
override WIDE: f32 = 60.0;

fn luma(c: vec3<f32>) -> f32 {
    return dot(c, vec3<f32>(0.299, 0.587, 0.114));
}

// Brightness that counts saturated colours too, so the teal water holds up beside the ducks.
fn value(c: vec3<f32>) -> f32 {
    return mix(luma(c), max(c.r, max(c.g, c.b)), 0.6);
}

// The mipmap level that averages `pt` points of screen into one sample.
fn lod_for(pt: f32) -> f32 {
    let texels = vec2<f32>(textureDimensions(lg_src, 0)) * lg_source.uv_scale / lg.resolution;
    return log2(max(pt * lg.scale * max(texels.x, texels.y), 1.0));
}

fn shade(uv: vec2<f32>, px: vec2<f32>) -> vec4<f32> {
    let c = src_lod(uv, lod_for(FINE)).rgb;
    let l = value(c);
    let wide = value(src_lod(uv, lod_for(WIDE)).rgb);

    // Local contrast: shading becomes a ramp of glyphs. Lines darker than their surroundings
    // become gaps; bright details like eyes are left alone.
    let relief = l + RELIEF * (l - wide);
    let ink = smoothstep(0.04, 0.18, wide - l) * INK;

    // Whites (eyes, towels, splashes) are the GIF's few details small enough to vanish in a cell,
    // so they go straight to the densest glyph.
    let white = smoothstep(0.62, 0.85, min(c.r, min(c.g, c.b)));
    let tone = max(smoothstep(BLACK, WHITE, relief) * (1.0 - ink), white) * (1.0 - 0.7 * lg.fail);
    let hue = max(mix(vec3<f32>(luma(c)), c, SATURATE), vec3<f32>(0.0));
    let rgb = hue / max(luma(hue), 0.001) * tone;
    return vec4<f32>(clamp(rgb, vec3<f32>(0.0), vec3<f32>(1.0)), 1.0);
}
