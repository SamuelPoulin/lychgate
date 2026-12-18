//! Making a theme from a picture or a GIF of your own. The builder writes a theme folder in the
//! cache as you choose; the preview draws it from there, and Apply installs it with the rest.

use std::fs;
use std::path::{Path, PathBuf};

use image::codecs::{jpeg::JpegEncoder, png::PngEncoder};
use image::{AnimationDecoder, DynamicImage, GenericImageView, ImageDecoder, ImageFormat};
use rune::Pixels;

use crate::assets::{MAX_SIDE, upright};
use crate::theme::{self, Theme};

/// The shader that grades a picture for an ASCII layer over it, as Ducks's does.
pub const GRADE: &str = include_str!("grade.wgsl");
const GRADE_FILE: &str = "grade.wgsl";
const MAX_PICTURE: u64 = 48 << 20;
/// Pictures past this aren't opened, for the memory decoding them would take: a phone's 108
/// megapixel photo opens, a 200 megapixel one doesn't.
const MAX_PIXELS: u64 = 120_000_000;
/// A JPEG made smaller for the login screen is saved at this quality.
const JPEG_QUALITY: u8 = 90;
/// The accent when a picture has no colour to offer.
const AMBER: [u8; 3] = [0xf0, 0xa0, 0x50];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Style {
    Picture,
    /// Redrawn as characters in its own colours, over a dim copy of it.
    Ascii,
    /// Only characters, graded first so its shapes read, with settings to tune: as Ducks.
    Graded,
}

pub const STYLES: [(Style, &str, &str); 3] = [
    (Style::Picture, "picture", "shown as it is, behind the form"),
    (
        Style::Ascii,
        "ascii over",
        "redrawn as characters in its colours, over a dim copy",
    ),
    (
        Style::Graded,
        "ascii",
        "only characters, graded so shapes read; tune it after",
    ),
];

/// A picture or GIF picked for a theme, checked and summed up.
pub struct Picture {
    pub path: PathBuf,
    pub file: String,
    /// Its size, upright.
    pub size: (u32, u32),
    /// Its size in the theme, when it's made smaller to fit what the login screen draws.
    pub shrunk: Option<(u32, u32)>,
    pub animated: bool,
    /// Accents to offer, most of the picture first, then a light neutral.
    pub palette: Vec<[u8; 3]>,
    pub thumb: Pixels,
    /// The file the theme holds, when it isn't the picked one as it is: made smaller, and upright
    /// as the camera said it was held, which the login screen reads in the picked one itself.
    redrawn: Option<Vec<u8>>,
}

impl Picture {
    /// Opens a png, jpg or gif, refusing anything a theme couldn't draw. A still picture larger
    /// than the login screen draws is made smaller to fit.
    pub fn open(path: &Path) -> Result<Picture, String> {
        let shown = path.file_name().unwrap_or_default().to_string_lossy();
        let len = fs::metadata(path).map_err(|e| format!("{shown}: {e}"))?.len();
        if len > MAX_PICTURE {
            return Err(format!("{shown} is over {} MB", MAX_PICTURE >> 20));
        }
        let reader = image::ImageReader::open(path)
            .and_then(|r| r.with_guessed_format())
            .map_err(|e| format!("{shown}: {e}"))?;
        let format = reader.format();
        let ext = match format {
            Some(ImageFormat::Png) => "png",
            Some(ImageFormat::Jpeg) => "jpg",
            Some(ImageFormat::Gif) => "gif",
            _ => return Err(format!("{shown} isn't a png, jpg or gif")),
        };
        let doesnt_open = |e: image::ImageError| format!("{shown} doesn't open: {e}");
        let decoder = reader.into_decoder().map_err(doesnt_open)?;
        // Sizes are checked before decoding, so a huge picture can't take the memory first.
        let (w, h) = decoder.dimensions();
        let fits = w <= MAX_SIDE && h <= MAX_SIDE;
        if ext == "gif" && !fits {
            return Err(format!(
                "{shown} is {w} × {h}: a GIF can be at most {MAX_SIDE} pixels a side"
            ));
        }
        if u64::from(w) * u64::from(h) > MAX_PIXELS {
            return Err(format!(
                "{shown} is {w} × {h}, over the {} megapixels a picture can be",
                MAX_PIXELS / 1_000_000
            ));
        }
        let mut first = upright(decoder).map_err(doesnt_open)?;
        let size = first.dimensions();
        if !fits {
            first = first.thumbnail(MAX_SIDE, MAX_SIDE);
        }
        let redrawn = if fits {
            None
        } else {
            Some(encode(&first, ext).map_err(|e| format!("{shown} couldn't be made smaller: {e}"))?)
        };
        let small = first.thumbnail(320, 200).to_rgba8();
        Ok(Picture {
            path: path.to_path_buf(),
            file: file_name(path, ext),
            size,
            shrunk: (!fits).then(|| (first.width(), first.height())),
            animated: ext == "gif" && gif_frames(path) > 1,
            palette: palette(&first),
            thumb: Pixels::from_rgba(small.width(), small.height(), small.into_raw()),
            redrawn,
        })
    }

    pub fn copy_to(&self, target: &Path) -> std::io::Result<()> {
        match &self.redrawn {
            Some(bytes) => fs::write(target, bytes),
            None => fs::copy(&self.path, target).map(drop),
        }
    }
}

fn encode(image: &DynamicImage, ext: &str) -> image::ImageResult<Vec<u8>> {
    let mut out = Vec::new();
    if ext == "jpg" {
        image.write_with_encoder(JpegEncoder::new_with_quality(&mut out, JPEG_QUALITY))?;
    } else {
        image.write_with_encoder(PngEncoder::new(&mut out))?;
    }
    Ok(out)
}

/// How many frames a GIF has, up to two: whether it moves.
fn gif_frames(path: &Path) -> usize {
    let Ok(file) = fs::File::open(path) else { return 0 };
    let Ok(gif) = image::codecs::gif::GifDecoder::new(std::io::BufReader::new(file)) else {
        return 0;
    };
    gif.into_frames().take(2).filter(Result::is_ok).count()
}

/// A name a theme can hold for a picture: `My Wallpaper (2).JPEG` is `my-wallpaper-2.jpg`.
fn file_name(path: &Path, ext: &str) -> String {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    format!("{}.{ext}", words(&stem, 48).unwrap_or_else(|| "picture".into()))
}

/// Letters with accents and ligatures, as plain ASCII.
const FOLDS: &[(&str, &str)] = &[
    ("àáâãäåāăą", "a"),
    ("çćĉċč", "c"),
    ("ďđ", "d"),
    ("èéêëēĕėęě", "e"),
    ("ĝğġģ", "g"),
    ("ĥħ", "h"),
    ("ìíîïĩīĭįı", "i"),
    ("ĵ", "j"),
    ("ķ", "k"),
    ("ĺļľŀł", "l"),
    ("ñńņňŉ", "n"),
    ("òóôõöøōŏő", "o"),
    ("ŕŗř", "r"),
    ("śŝşšș", "s"),
    ("ţťŧț", "t"),
    ("ùúûüũūŭůűų", "u"),
    ("ŵ", "w"),
    ("ýÿŷ", "y"),
    ("źżž", "z"),
    ("æ", "ae"),
    ("œ", "oe"),
    ("ß", "ss"),
    ("þ", "th"),
    ("ð", "d"),
];

/// Lowercase letters and digits in runs joined by `-`, at most `max` long, accents dropped;
/// none if there are none.
fn words(text: &str, max: usize) -> Option<String> {
    let mut out = String::new();
    for c in text.chars().flat_map(char::to_lowercase) {
        let mut ascii = [0; 4];
        let plain = match c {
            'a'..='z' | '0'..='9' => &*c.encode_utf8(&mut ascii),
            _ => FOLDS.iter().find(|(from, _)| from.contains(c)).map_or("", |(_, to)| to),
        };
        if !plain.is_empty() {
            if out.len() + plain.len() > max {
                break;
            }
            out.push_str(plain);
        } else if !out.is_empty() && !out.ends_with('-') && out.len() < max {
            out.push('-');
        }
    }
    let out = out.trim_end_matches('-');
    (!out.is_empty()).then(|| out.to_string())
}

/// A theme folder's name from a theme's: `My Ducks!` is `my-ducks`.
pub fn slug(name: &str) -> String {
    words(name, 40).unwrap_or_else(|| "mine".into())
}

/// Accents from the picture: its vivid hues, by how much of it they cover, made bright enough to
/// read on the dark form; then a light neutral from its own pale tones.
pub fn palette(image: &DynamicImage) -> Vec<[u8; 3]> {
    let small = image.thumbnail(64, 64).to_rgb8();
    // Weight, then weighted red, green and blue: per twelfth of the hue circle, and of pale tones.
    let mut bins = [[0.0f32; 4]; 12];
    let mut pale = [0.0f32; 4];
    let add = |sum: &mut [f32; 4], [r, g, b]: [f32; 3], w: f32| {
        *sum = [sum[0] + w, sum[1] + r * w, sum[2] + g * w, sum[3] + b * w];
    };
    let mean = |sum: &[f32; 4]| hsv([sum[1] / sum[0], sum[2] / sum[0], sum[3] / sum[0]]);
    for p in small.pixels() {
        let c = p.0.map(|v| f32::from(v) / 255.0);
        let (h, s, v) = hsv(c);
        if s > 0.3 && v > 0.25 {
            add(&mut bins[((h * 12.0) as usize).min(11)], c, s * v);
        }
        if v > 0.6 {
            add(&mut pale, c, 1.0);
        }
    }
    let total: f32 = bins.iter().map(|b| b[0]).sum();
    let mut ranked: Vec<[f32; 4]> = bins.into_iter().filter(|b| b[0] > total * 0.04).collect();
    ranked.sort_by(|a, b| b[0].total_cmp(&a[0]));
    let vivid = ranked.iter().take(4).map(|b| {
        let (h, s, v) = mean(b);
        bytes(rgb(h, s.clamp(0.35, 0.8), v.max(0.85)))
    });
    let mut out: Vec<[u8; 3]> = vivid.collect();
    if out.is_empty() {
        out.push(AMBER);
    }
    let neutral = if pale[0] > 0.0 {
        let (h, s, _) = mean(&pale);
        bytes(rgb(h, s.min(0.12), 0.92))
    } else {
        [0xe8, 0xe4, 0xdc]
    };
    out.push(neutral);
    out
}

fn hsv([r, g, b]: [f32; 3]) -> (f32, f32, f32) {
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    let h = if d == 0.0 {
        0.0
    } else if max == r {
        ((g - b) / d).rem_euclid(6.0) / 6.0
    } else if max == g {
        ((b - r) / d + 2.0) / 6.0
    } else {
        ((r - g) / d + 4.0) / 6.0
    };
    (h, if max > 0.0 { d / max } else { 0.0 }, max)
}

fn rgb(h: f32, s: f32, v: f32) -> [f32; 3] {
    let f = |n: f32| {
        let k = (n + h * 6.0) % 6.0;
        v - v * s * k.min(4.0 - k).clamp(0.0, 1.0)
    };
    [f(5.0), f(3.0), f(1.0)]
}

fn bytes(c: [f32; 3]) -> [u8; 3] {
    c.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8)
}

pub fn hex([r, g, b]: [u8; 3]) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

/// theme.toml for a picture drawn in `style`.
pub fn theme_toml(name: &str, style: Style, file: &str, animated: bool, accent: [u8; 3]) -> String {
    let what = if animated { "GIF" } else { "picture" };
    let (about, layers) = match style {
        Style::Picture => (
            format!("Your {what}, behind the form"),
            format!("[[layer]]\ntype = \"image\"\nsource = \"{file}\"\n"),
        ),
        Style::Ascii => (
            format!("Your {what} as colour ASCII, over a dim copy of it"),
            format!(
                "[[layer]]\ntype = \"image\"\nsource = \"{file}\"\nopacity = 0.35\n\n\
                 [[layer]]\ntype = \"ascii\"\nsource = \"{file}\"\ncharset = \"  .:-=+*#\"\ncell = 10\nedges = true\n"
            ),
        ),
        Style::Graded => (
            format!("Your {what} drawn only in characters, graded first so its shapes read"),
            format!(
                "[[layer]]\ntype = \"shader\"\nfile = \"{GRADE_FILE}\"\nsource = \"{file}\"\n\n\
                 [[layer]]\ntype = \"ascii\"\ncharset = \" .,:;i1tfLCG08@\"\ncell = 9\nunder = 0\n"
            ),
        ),
    };
    let name = toml_edit::Value::from(name).to_string();
    let accent = hex(accent);
    format!(
        "#:schema https://raw.githubusercontent.com/SamuelPoulin/lychgate/main/docs/theme.schema.json\n\
         # {about}. Made in Lychgate's settings window.\n\
         version = 1\n\
         name = {name}\n\n\
         [ui]\n\
         background = \"#000000\"\n\
         text = \"#f2eee8\"\n\
         muted = \"#f2eee880\"\n\
         accent = \"{accent}\"\n\
         panel = \"#000000b0\"\n\
         error = \"#e0503c\"\n\n\
         [effects]\n\
         fail = \"flash\"\n\
         success = \"fade\"\n\n\
         {layers}"
    )
}

/// A theme being made: what's chosen so far, and the folder it's written to.
pub struct Builder {
    pub picture: Option<Picture>,
    pub style: Style,
    pub accent: usize,
    pub error: Option<String>,
    /// Where the theme is written; the preview draws it from here.
    pub dir: PathBuf,
}

impl Builder {
    pub fn new(dir: PathBuf) -> Builder {
        let _ = fs::remove_dir_all(&dir);
        Builder {
            picture: None,
            style: Style::Ascii,
            accent: 0,
            error: None,
            dir,
        }
    }

    pub fn accent(&self) -> [u8; 3] {
        let palette = self.picture.as_ref().map(|p| p.palette.as_slice()).unwrap_or_default();
        palette.get(self.accent).copied().unwrap_or(AMBER)
    }

    /// The name as `typed`, else from the picture's file.
    pub fn name(&self, typed: &str) -> String {
        let typed: String = typed.chars().filter(|c| !c.is_control()).take(48).collect();
        let typed = typed.trim();
        if !typed.is_empty() {
            return typed.to_string();
        }
        let stem = self.picture.as_ref().and_then(|p| p.file.rsplit_once('.'));
        stem.map_or_else(|| "Mine".into(), |(s, _)| s.replace('-', " "))
    }

    pub fn set_picture(&mut self, picture: Picture) {
        // A GIF reads best as characters, a still picture as itself.
        if self.picture.is_none() && !picture.animated {
            self.style = Style::Picture;
        }
        self.picture = Some(picture);
        self.accent = 0;
        self.error = None;
    }

    /// Writes the theme for what's chosen, named as `typed`: its picture, copied once, then
    /// theme.toml and the grading shader if the style takes one.
    pub fn write(&self, typed: &str) -> Result<(), String> {
        let Some(p) = &self.picture else { return Ok(()) };
        let fail = |e: std::io::Error| format!("couldn't write the theme in {}: {e}", self.dir.display());
        fs::create_dir_all(&self.dir).map_err(fail)?;
        let target = self.dir.join(&p.file);
        if !target.exists() {
            for entry in fs::read_dir(&self.dir).map_err(fail)?.flatten() {
                let _ = fs::remove_file(entry.path());
            }
            p.copy_to(&target).map_err(fail)?;
        }
        let grade = self.dir.join(GRADE_FILE);
        if self.style == Style::Graded {
            fs::write(&grade, GRADE).map_err(fail)?;
        } else if grade.exists() {
            fs::remove_file(&grade).map_err(fail)?;
        }
        let text = theme_toml(&self.name(typed), self.style, &p.file, p.animated, self.accent());
        fs::write(self.dir.join(theme::FILE), text).map_err(fail)
    }
}

/// Puts `picture` in the theme at `dir` in place of the first picture it draws, wherever its
/// layers draw it, and keeps everything else, comments included.
pub fn replace_picture(dir: &Path, picture: &Picture) -> Result<(), String> {
    let theme = Theme::load(dir).map_err(|e| e.to_string())?;
    let old = theme.picture().ok_or("there's no picture to replace")?.to_string();
    // A name of its own, unless it takes the old one's place.
    let mut file = picture.file.clone();
    let mut n = 2;
    while file != old && dir.join(&file).exists() {
        let (stem, ext) = picture.file.rsplit_once('.').unwrap_or((&picture.file, "png"));
        file = format!("{stem}-{n}.{ext}");
        n += 1;
    }
    let path = dir.join(theme::FILE);
    let text = fs::read_to_string(&path).map_err(|e| e.to_string())?;
    let mut doc: toml_edit::DocumentMut = text.parse().map_err(|e| format!("{}: {e}", path.display()))?;
    let layers = doc.get_mut("layer").and_then(toml_edit::Item::as_array_of_tables_mut);
    for layer in layers.into_iter().flat_map(toml_edit::ArrayOfTables::iter_mut) {
        if let Some(source) = layer.get_mut("source").and_then(toml_edit::Item::as_value_mut)
            && source.as_str() == Some(old.as_str())
        {
            crate::install::replace_value(source, file.as_str());
        }
    }
    let fail = |e: std::io::Error| format!("couldn't change the theme in {}: {e}", dir.display());
    picture.copy_to(&dir.join(&file)).map_err(fail)?;
    fs::write(&path, doc.to_string()).map_err(fail)?;
    let still_named = Theme::load(dir).is_ok_and(|t| t.files().any(|f| f == old));
    if file != old && !still_named {
        fs::remove_file(dir.join(&old)).map_err(fail)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Config, Params};
    use crate::install::{self, Batch, Paths, ThemeFiles};
    use crate::layers;
    use image::metadata::Orientation;
    use image::{Rgb, RgbImage, Rgba, RgbaImage};

    /// A still picture and a GIF of two frames, as someone might pick.
    fn pictures(dir: &Path) -> (PathBuf, PathBuf) {
        let still = dir.join("Harbour at Dusk.png");
        let image = RgbImage::from_fn(96, 60, |x, y| Rgb([(x * 2) as u8, 90, (y * 4) as u8]));
        image.save(&still).unwrap();
        let gif = dir.join("ducks.gif");
        let frames = (0..2u8).map(|i| {
            let image = RgbaImage::from_fn(48, 30, move |x, _| Rgba([200, (x as u8) * 5, 40 + i * 100, 255]));
            image::Frame::new(image)
        });
        let mut encoder = image::codecs::gif::GifEncoder::new(fs::File::create(&gif).unwrap());
        encoder.encode_frames(frames).unwrap();
        drop(encoder);
        (still, gif)
    }

    /// As the helper's check does, in this process: the login screen loads the theme with the
    /// config it will have.
    fn loads(config: &Path, id: &str, dir: &Path) -> Result<(), String> {
        let params = Config::load(Some(config)).map_err(|e| e.to_string())?.params(id);
        layers::load(dir, &params).map(drop).map_err(|e| e.to_string())
    }

    #[test]
    fn a_theme_made_here_loads_and_installs_in_every_style() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let (still, gif) = pictures(root);
        let paths = Paths {
            etc: root.join("etc"),
            bundled: root.join("bundled"),
        };
        let styles = [Style::Picture, Style::Ascii, Style::Graded, Style::Ascii];
        for (i, (path, style)) in [&still, &still, &gif, &gif].into_iter().zip(styles).enumerate() {
            let mut b = Builder::new(root.join("builder"));
            let picture = Picture::open(path).unwrap();
            assert_eq!(picture.animated, path == &gif);
            b.set_picture(picture);
            b.style = style;
            b.write("Été à la mer").unwrap();
            layers::load(&b.dir, &Params::default()).unwrap_or_else(|e| panic!("{style:?}: {e}"));
            let id = format!("ete-a-la-mer-{i}");
            assert_eq!(slug(&b.name("Été à la mer")), "ete-a-la-mer");
            let config = Some(format!("theme = \"{id}\"\n"));
            let themes = vec![ThemeFiles::read(&id, &b.dir).unwrap()];
            let batch = Batch {
                config,
                themes,
                ..Default::default()
            };
            let batch = Batch::decode(&batch.encode()).unwrap();
            install::apply(&paths, &batch, &loads).unwrap_or_else(|e| panic!("{style:?}: {e}"));
            let installed = paths.etc.join("themes").join(&id);
            let theme = Theme::load(&installed).unwrap();
            assert_eq!(theme.name, "Été à la mer");
            assert!(fs::read_to_string(paths.etc.join("config.toml")).unwrap().contains(&id));
        }
    }

    #[test]
    fn replacing_a_picture_keeps_the_rest_of_the_theme() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let (still, gif) = pictures(root);
        let mut b = Builder::new(root.join("theme"));
        b.set_picture(Picture::open(&gif).unwrap());
        b.style = Style::Graded;
        b.write("Pond").unwrap();
        let toml = b.dir.join(theme::FILE);
        let text = fs::read_to_string(&toml)
            .unwrap()
            .replace("cell = 9", "cell = 9 # as I like it");
        fs::write(&toml, text).unwrap();
        replace_picture(&b.dir, &Picture::open(&still).unwrap()).unwrap();
        let text = fs::read_to_string(&toml).unwrap();
        assert!(text.contains("source = \"harbour-at-dusk.png\""), "{text}");
        assert!(text.contains("cell = 9 # as I like it"), "{text}");
        // The old picture is gone once nothing draws it.
        assert!(!b.dir.join("ducks.gif").exists());
        layers::load(&b.dir, &Params::default()).unwrap();
    }

    #[test]
    fn a_picture_too_big_for_the_login_screen_is_made_smaller() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        // Thin, so it's quick to make, but wider than the login screen draws.
        let wide = MAX_SIDE + 104;
        let still = |x: u32, _| Rgb([(x % 256) as u8, 90, 160]);
        let png = root.join("scan.png");
        RgbImage::from_fn(wide, 40, still).save(&png).unwrap();
        let jpg = root.join("photo.jpg");
        RgbImage::from_fn(wide, 40, still).save(&jpg).unwrap();
        for path in [&png, &jpg] {
            let picture = Picture::open(path).unwrap();
            assert_eq!(picture.size, (wide, 40));
            let (w, h) = picture.shrunk.expect("made smaller");
            assert!(w == MAX_SIDE && h <= 40, "{w} × {h}");
            let mut b = Builder::new(root.join("builder"));
            b.set_picture(picture);
            b.write("Scan").unwrap();
            // As the preview and the login screen load it.
            layers::load(&b.dir, &Params::default()).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            let file = b.dir.join(&b.picture.as_ref().unwrap().file);
            assert_eq!(image::image_dimensions(&file).unwrap(), (w, h));
        }
        // A GIF can't be made smaller here without losing how it moves: it's refused.
        let gif = root.join("wide.gif");
        let mut encoder = image::codecs::gif::GifEncoder::new(fs::File::create(&gif).unwrap());
        let frame = image::Frame::new(RgbaImage::from_pixel(wide, 1, Rgba([9, 9, 9, 255])));
        encoder.encode_frame(frame).unwrap();
        drop(encoder);
        let refused = Picture::open(&gif).err().expect("refused");
        assert!(refused.contains("a GIF can be at most 4096 pixels a side"), "{refused}");
    }

    #[test]
    fn a_photo_saved_sideways_stands_upright() {
        use image::ImageEncoder;
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        // Red on the left, blue on the right, as the sensor saw it; EXIF orientation 6 says to
        // turn it a quarter clockwise to stand it up, red at the top.
        let sideways = |name: &str, w: u32, h: u32| {
            let exif = vec![
                0x49, 0x49, 0x2a, 0x00, 0x08, 0x00, 0x00, 0x00, 0x01, 0x00, 0x12, 0x01, 0x03, 0x00, 0x01, 0x00, 0x00,
                0x00, 0x06, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            ];
            let (red, blue) = (Rgb([220, 30, 30]), Rgb([30, 30, 220]));
            let image = RgbImage::from_fn(w, h, |x, _| if x < w / 2 { red } else { blue });
            let path = root.join(name);
            let mut encoder = image::codecs::jpeg::JpegEncoder::new(fs::File::create(&path).unwrap());
            encoder.set_exif_metadata(exif).unwrap();
            encoder.encode_image(&image).unwrap();
            path
        };
        // As the login screen draws it: `w` by `h`, red over blue.
        let upright = |path: &Path, w: u32, h: u32| {
            let frames = crate::assets::Frames::load(path).unwrap();
            assert_eq!((frames.width, frames.height), (w, h), "{}", path.display());
            let at = |y: u32| &frames.frames[0][((y * w + w / 2) * 4) as usize..][..4];
            let (top, bottom) = (at(h / 8), at(h - h / 8));
            assert!(top[0] > 150 && top[2] < 100, "red at the top: {top:?}");
            assert!(bottom[2] > 150 && bottom[0] < 100, "blue at the bottom: {bottom:?}");
        };

        // The login screen turns it itself, so the builder keeps the file as it is.
        let photo = sideways("phone.jpg", 64, 32);
        upright(&photo, 32, 64);
        let picture = Picture::open(&photo).unwrap();
        assert_eq!((picture.size, picture.shrunk), ((32, 64), None));
        let mut b = Builder::new(root.join("builder"));
        b.set_picture(picture);
        b.write("Phone").unwrap();
        assert_eq!(fs::read(b.dir.join("phone.jpg")).unwrap(), fs::read(&photo).unwrap());

        // Made smaller, it's saved upright, with no turn left for anything to make twice.
        let tall = MAX_SIDE + 104;
        let big = sideways("big.jpg", tall, 32);
        let picture = Picture::open(&big).unwrap();
        assert_eq!(picture.size, (32, tall));
        let (w, h) = picture.shrunk.expect("made smaller");
        assert_eq!(h, MAX_SIDE);
        b.set_picture(picture);
        b.write("Big").unwrap();
        let kept = b.dir.join("big.jpg");
        let mut decoder = image::ImageReader::open(&kept).unwrap().into_decoder().unwrap();
        assert_eq!(decoder.orientation().unwrap(), Orientation::NoTransforms);
        upright(&kept, w, h);
    }

    #[test]
    fn names_become_folder_and_file_names() {
        assert_eq!(slug("My Ducks!"), "my-ducks");
        assert_eq!(slug("  "), "mine");
        assert_eq!(slug("Été 2024"), "ete-2024");
        assert_eq!(slug("Cœur de forêt"), "coeur-de-foret");
        assert_eq!(slug("鴨"), "mine");
        let file = |path: &str, ext| file_name(Path::new(path), ext);
        assert_eq!(file("/x/My Wallpaper (2).JPEG", "jpg"), "my-wallpaper-2.jpg");
        assert_eq!(file("/x/%%%.gif", "gif"), "picture.gif");
        for name in ["My Ducks!", "a\"b\\c", "Ünïcode ✓"] {
            for style in [Style::Picture, Style::Ascii, Style::Graded] {
                let text = theme_toml(name, style, "p.png", false, [1, 2, 3]);
                let theme: Theme = toml::from_str(&text).unwrap_or_else(|e| panic!("{text}\n{e}"));
                assert_eq!(theme.name, name);
            }
        }
    }

    #[test]
    fn the_palette_offers_the_pictures_own_colours() {
        // Mostly blue sky over some red: blue first, then red, then a pale neutral.
        let image = RgbImage::from_fn(64, 64, |_, y| Rgb(if y < 48 { [40, 90, 220] } else { [200, 30, 30] }));
        let offered = palette(&DynamicImage::ImageRgb8(image));
        assert_eq!(offered.len(), 3, "{offered:?}");
        let [r, g, b] = offered[0];
        assert!(b > r && b > g, "{offered:?}");
        let [r, g, b] = offered[1];
        assert!(r > g && r > b, "{offered:?}");
        // Grey has no hue to offer: amber, then the neutral.
        let grey = RgbImage::from_pixel(8, 8, Rgb([128, 128, 128]));
        assert_eq!(palette(&DynamicImage::ImageRgb8(grey))[0], AMBER);
    }
}
