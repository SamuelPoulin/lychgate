// The built-in "image" shader: the source picture, fitted.
fn shade(uv: vec2<f32>, px: vec2<f32>) -> vec4<f32> {
    return src(uv);
}
