//! The Rust structs in `uniforms` must match the WGSL ones byte for byte.

use std::mem::{offset_of, size_of};

use lychgate::uniforms::{Ascii, LgSource, Lychgate, Place};

const PRELUDE: &str = include_str!("../src/shaders/prelude.wgsl");
const ASCII: &str = include_str!("../src/shaders/ascii.wgsl");
const BLIT: &str = include_str!("../src/shaders/blit.wgsl");

/// Each member's name and offset, and the struct's size, as naga lays out `name` in `wgsl`.
fn wgsl_layout(wgsl: &str, name: &str) -> (Vec<(String, u32)>, u32) {
    let module = naga::front::wgsl::parse_str(wgsl).unwrap();
    let (_, ty) = module
        .types
        .iter()
        .find(|(_, t)| t.name.as_deref() == Some(name))
        .expect(name);
    let naga::TypeInner::Struct { members, span } = &ty.inner else {
        panic!("{name} isn't a struct")
    };
    (
        members.iter().map(|m| (m.name.clone().unwrap(), m.offset)).collect(),
        *span,
    )
}

macro_rules! assert_layout {
    ($wgsl:expr, $name:literal, $rust:ty, [$($field:ident),*]) => {
        let rust = (vec![$((stringify!($field).to_string(), offset_of!($rust, $field) as u32)),*], size_of::<$rust>() as u32);
        assert_eq!(wgsl_layout($wgsl, $name), rust, $name);
    };
}

#[test]
fn rust_and_wgsl_agree() {
    assert_layout!(
        PRELUDE,
        "Lychgate",
        Lychgate,
        [
            field, screen, background, text, muted, accent, panel, error, resolution, time, scale, typing, since_key,
            fail, success, chars, opacity, _pad
        ]
    );
    assert_layout!(PRELUDE, "LgSource", LgSource, [uv_scale, frame, present]);
    let ascii = format!("{PRELUDE}\n{ASCII}");
    assert_layout!(
        &ascii,
        "Ascii",
        Ascii,
        [cell, glyphs, mode, edges, palette_len, below_src, under, color, palette]
    );
    assert_layout!(BLIT, "Place", Place, [rect, viewport, encoded, _pad, radii]);
}
