//! What shaders read from uniform buffers, laid out as the WGSL structs of the same names.
//! `tests/uniforms.rs` checks each against its WGSL; none has implicit padding.

use bytemuck::{Pod, Zeroable};

use crate::theme::{Color, MAX_PALETTE};

/// `Lychgate` in prelude.wgsl.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
pub struct Lychgate {
    pub field: [f32; 4],
    pub screen: [f32; 4],
    pub background: [f32; 4],
    pub text: [f32; 4],
    pub muted: [f32; 4],
    pub accent: [f32; 4],
    pub panel: [f32; 4],
    pub error: [f32; 4],
    pub resolution: [f32; 2],
    pub time: f32,
    pub scale: f32,
    pub typing: f32,
    pub since_key: f32,
    pub fail: f32,
    pub success: f32,
    pub chars: f32,
    pub opacity: f32,
    pub _pad: [f32; 2],
}

/// `LgSource` in prelude.wgsl.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct LgSource {
    pub uv_scale: [f32; 2],
    pub frame: u32,
    pub present: u32,
}

/// `Ascii` in ascii.wgsl.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct Ascii {
    pub cell: [f32; 2],
    pub glyphs: u32,
    pub mode: u32,
    pub edges: u32,
    pub palette_len: u32,
    pub below_src: u32,
    pub under: f32,
    pub color: [f32; 4],
    pub palette: [[f32; 4]; MAX_PALETTE],
}

impl Ascii {
    pub const SOURCE_COLORS: u32 = 0;
    pub const ONE_COLOR: u32 = 1;
    pub const PALETTE: u32 = 2;
}

/// `Place` in blit.wgsl.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct Place {
    pub rect: [f32; 4],
    pub viewport: [f32; 2],
    pub encoded: f32,
    pub _pad: f32,
    /// The slot's corners, in device pixels: top left, top right, bottom right, bottom left.
    pub radii: [f32; 4],
}

/// Straight alpha, sRGB-encoded, as shaders work.
pub fn rgba(c: &Color) -> [f32; 4] {
    [c.r, c.g, c.b, c.a]
}
