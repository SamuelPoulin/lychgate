//! An invisible cursor theme for cage. cage draws its own arrow until the greeter's window takes
//! the pointer, and again whenever an input device appears (as when a session hands them back on
//! logout), over the cursor the greeter hid. cage always loads the theme named `default`.

use std::path::Path;

const IMAGE: u32 = 0xfffd_0002;
const SIZE: u32 = 24;

/// Writes the theme under `dir`, for `XCURSOR_PATH`.
pub fn write(dir: &Path) -> std::io::Result<()> {
    let cursors = dir.join("default/cursors");
    std::fs::create_dir_all(&cursors)?;
    std::fs::write(cursors.join("default"), xcursor())
}

/// A one-pixel transparent Xcursor file: header, table of contents, then the image.
pub fn xcursor() -> Vec<u8> {
    let words: [u32; 16] = [
        u32::from_le_bytes(*b"Xcur"),
        16,       // header bytes
        0x1_0000, // version
        1,        // entries
        IMAGE,
        SIZE,
        28, // where the image starts
        36, // image header bytes
        IMAGE,
        SIZE,
        1, // version
        1, // width
        1, // height
        0, // hotspot x
        0, // hotspot y
        0, // delay
    ];
    // Its one ARGB pixel, clear.
    words.iter().chain(&[0]).flat_map(|w| w.to_le_bytes()).collect()
}
