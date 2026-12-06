//! Pictures, GIFs and fonts: decoded, mipmapped and rasterized for the GPU.

use std::path::Path;

use ab_glyph::{Font, FontVec, PxScale, ScaleFont};
use image::AnimationDecoder;

use crate::error::{Error, Result, io};

/// Frames past this are refused; trim or shorten the GIF.
pub const MAX_FRAMES: usize = 256;
/// Decoded pixels across one source, in bytes.
pub const MAX_BYTES: usize = 512 << 20;
pub const MAX_SIDE: u32 = 4096;

/// Glyphs drawn along edges when `edges = true`, appended after the charset.
pub const EDGE_GLYPHS: [char; 4] = ['|', '/', '-', '\\'];

/// An image or GIF: same-size RGBA frames (sRGB-encoded) and how long each shows.
pub struct Frames {
    pub width: u32,
    pub height: u32,
    pub frames: Vec<Vec<u8>>,
    pub delays_ms: Vec<u32>,
}

impl Frames {
    pub fn load(path: &Path) -> Result<Frames> {
        let image = |source| Error::Image {
            path: path.into(),
            source,
        };
        let reader = image::ImageReader::open(path)
            .map_err(io(path))?
            .with_guessed_format()
            .map_err(io(path))?;
        let out = if reader.format() == Some(image::ImageFormat::Gif) {
            let frames = image::codecs::gif::GifDecoder::new(reader.into_inner())
                .and_then(|gif| gif.into_frames().collect_frames())
                .map_err(image)?;
            let refuse = |reason: String| Error::File {
                path: path.into(),
                reason,
            };
            if frames.len() > MAX_FRAMES {
                return Err(refuse(format!("{} frames, at most {MAX_FRAMES}", frames.len())));
            }
            let (width, height) = frames
                .first()
                .map(|f| f.buffer().dimensions())
                .ok_or_else(|| refuse("no frames".into()))?;
            let delays_ms = frames
                .iter()
                .map(|f| {
                    let (n, d) = f.delay().numer_denom_ms();
                    (n / d.max(1)).max(20)
                })
                .collect();
            Frames {
                width,
                height,
                frames: frames.into_iter().map(|f| f.into_buffer().into_raw()).collect(),
                delays_ms,
            }
        } else {
            let img = reader.decode().map_err(image)?.into_rgba8();
            Frames {
                width: img.width(),
                height: img.height(),
                frames: vec![img.into_raw()],
                delays_ms: vec![0],
            }
        };
        let refuse = |reason: String| {
            Err(Error::File {
                path: path.into(),
                reason,
            })
        };
        if out.width > MAX_SIDE || out.height > MAX_SIDE {
            return refuse(format!(
                "{}x{} is larger than {MAX_SIDE}px on a side",
                out.width, out.height
            ));
        }
        if out.frames.len() * (out.width * out.height * 4) as usize > MAX_BYTES {
            return refuse(format!("decodes to more than {} MB", MAX_BYTES >> 20));
        }
        Ok(out)
    }

    /// One transparent pixel, for layers without a file.
    pub fn blank() -> Frames {
        Frames {
            width: 1,
            height: 1,
            frames: vec![vec![0; 4]],
            delays_ms: vec![0],
        }
    }

    pub fn animated(&self) -> bool {
        self.frames.len() > 1
    }

    /// Each frame, then each smaller by half down to 1×1, as the GPU wants mipmaps: a shader
    /// reading a big picture through small cells gets each cell's average.
    pub fn mips(&self) -> Vec<Vec<(u32, u32, Vec<u8>)>> {
        self.frames
            .iter()
            .map(|rgba| {
                let image =
                    image::RgbaImage::from_raw(self.width, self.height, rgba.clone()).expect("frames match their size");
                std::iter::successors(Some(image), |prev| {
                    let (w, h) = prev.dimensions();
                    (w > 1 || h > 1).then(|| {
                        image::imageops::resize(
                            prev,
                            (w / 2).max(1),
                            (h / 2).max(1),
                            image::imageops::FilterType::Triangle,
                        )
                    })
                })
                .map(|level| (level.width(), level.height(), level.into_raw()))
                .collect()
            })
            .collect()
    }

    /// The frame showing `t` seconds in, looping.
    pub fn frame_at(&self, t: f64) -> u32 {
        let total: u64 = self.delays_ms.iter().map(|&d| d as u64).sum();
        if total == 0 {
            return 0;
        }
        let mut at = (t * 1000.0) as u64 % total;
        for (i, &d) in self.delays_ms.iter().enumerate() {
            if at < d as u64 {
                return i as u32;
            }
            at -= d as u64;
        }
        0
    }
}

/// A one-row strip of glyph coverage (R8), each glyph `cell` pixels.
pub struct Atlas {
    pub cell: [u32; 2],
    pub glyphs: u32,
    pub pixels: Vec<u8>,
}

impl Atlas {
    pub fn render(font: &FontVec, chars: &[char], height_px: u32) -> Atlas {
        let scale = PxScale::from(height_px as f32);
        let scaled = font.as_scaled(scale);
        let width = scaled.h_advance(font.glyph_id('M')).round().max(1.0) as u32;
        let (cw, ch) = (width, height_px.max(1));
        let stride = cw * chars.len() as u32;
        let mut pixels = vec![0u8; (stride * ch) as usize];
        let baseline = (ch as f32 + scaled.ascent() + scaled.descent()) / 2.0;
        for (i, &c) in chars.iter().enumerate() {
            let id = font.glyph_id(c);
            let left = (cw as f32 - scaled.h_advance(id)) / 2.0;
            let glyph = id.with_scale_and_position(scale, ab_glyph::point(i as f32 * cw as f32 + left, baseline));
            let Some(outline) = font.outline_glyph(glyph) else {
                continue;
            };
            let b = outline.px_bounds();
            outline.draw(|x, y, cov| {
                let (x, y) = (b.min.x as i32 + x as i32, b.min.y as i32 + y as i32);
                let cell_x = x - (i as u32 * cw) as i32;
                if cell_x >= 0 && cell_x < cw as i32 && y >= 0 && y < ch as i32 {
                    let p = &mut pixels[(y as u32 * stride + x as u32) as usize];
                    *p = p.saturating_add((cov * 255.0) as u8);
                }
            });
        }
        Atlas {
            cell: [cw, ch],
            glyphs: chars.len() as u32,
            pixels,
        }
    }
}

pub fn load_font(path: &Path) -> Result<FontVec> {
    let bytes = std::fs::read(path).map_err(io(path))?;
    FontVec::try_from_vec(bytes).map_err(|e| Error::File {
        path: path.into(),
        reason: e.to_string(),
    })
}

/// The system's default monospace font.
pub fn system_mono() -> Result<FontVec> {
    let mut fonts = fontique::Collection::new(fontique::CollectionOptions {
        shared: false,
        system_fonts: true,
    });
    let family = fonts
        .generic_families(fontique::GenericFamily::Monospace)
        .next()
        .ok_or(Error::NoMonospace)?;
    let font = fonts
        .family(family)
        .and_then(|f| f.default_font().cloned())
        .ok_or(Error::NoMonospace)?;
    let blob = font.load(None).ok_or(Error::NoMonospace)?;
    FontVec::try_from_vec_and_index(blob.data().to_vec(), font.index()).map_err(|_| Error::NoMonospace)
}
