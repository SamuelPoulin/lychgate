// On success: fades to the background color.
fn shade(uv: vec2<f32>, px: vec2<f32>) -> vec4<f32> {
    return vec4<f32>(lg.background.rgb, lg.success);
}
