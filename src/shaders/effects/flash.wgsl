// On a wrong password: a wash of the error color.
fn shade(uv: vec2<f32>, px: vec2<f32>) -> vec4<f32> {
    return vec4<f32>(lg.error.rgb, 0.4 * lg.fail);
}
