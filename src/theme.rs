//! Themes: a folder with `theme.toml` and the files it names. Schema: `docs/theme.schema.json`.

use std::path::{Path, PathBuf};

use schemars::JsonSchema;
use serde::Deserialize;

use crate::error::{Error, Result, io};
use crate::files;

pub const FILE: &str = "theme.toml";
pub const VERSION: u32 = 1;
pub const MAX_PALETTE: usize = 8;
/// Few enough that the glyph atlas fits any GPU's widest texture.
pub const MAX_CHARSET: usize = 256;

/// Where a theme's name is looked up: the repo's while developing, the system's own, then the
/// bundled ones.
pub const ROOTS: &[&str] = &["themes", "/etc/lychgate/themes", "/usr/share/lychgate/themes"];

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Theme {
    /// The theme format: 1.
    pub version: u32,
    pub name: String,
    #[serde(default)]
    pub ui: Ui,
    #[serde(default)]
    pub effects: Effects,
    /// Drawn bottom to top.
    #[serde(default, rename = "layer")]
    pub layers: Vec<Layer>,
    #[serde(skip)]
    pub dir: PathBuf,
}

/// The form's colors, in any CSS form: `#rrggbbaa`, `rgb(…)`, a name… Shaders see them too, as
/// `lg.background`, `lg.accent`…
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, default)]
pub struct Ui {
    /// The form's font. Default: the system monospace.
    pub font: Option<Font>,
    /// Under all layers.
    #[schemars(with = "String")]
    pub background: Color,
    #[schemars(with = "String")]
    pub text: Color,
    /// Labels, date, borders.
    #[schemars(with = "String")]
    pub muted: Color,
    /// Host name, cursor, success effect.
    #[schemars(with = "String")]
    pub accent: Color,
    /// The login box.
    #[schemars(with = "String")]
    pub panel: Color,
    /// Failure effect, notices.
    #[schemars(with = "String")]
    pub error: Color,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Font {
    /// A font file in the theme.
    pub file: String,
    /// The family name inside it.
    pub family: String,
}

pub type Color = csscolorparser::Color;

impl Default for Ui {
    fn default() -> Self {
        let css = |s: &str| s.parse().expect("built-in colors parse");
        Ui {
            font: None,
            background: css("#000000"),
            text: css("#d8d8d8"),
            muted: css("#d8d8d880"),
            accent: css("#d8d8d8"),
            panel: css("#000000c0"),
            error: css("#e0574a"),
        }
    }
}

/// Played over the whole screen on a wrong or right password. "none" leaves it to the layers,
/// through `lg.fail` and `lg.success`.
#[derive(Debug, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, default)]
pub struct Effects {
    pub fail: Fail,
    pub success: Success,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Fail {
    None,
    /// Torn, color-split bands.
    #[default]
    Glitch,
    /// A wash of the error color.
    Flash,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Success {
    None,
    /// Burns away in blocks with glowing edges.
    #[default]
    Dissolve,
    /// Collapses to a line, then a point, like an old tube.
    Crt,
    Fade,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Layer {
    Image(Image),
    Shader(Shader),
    Ascii(Ascii),
}

/// A picture or GIF.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Image {
    /// A png, jpg or gif.
    pub source: String,
    #[serde(default)]
    pub fit: Fit,
    #[serde(default = "one")]
    #[schemars(range(min = 0, max = 1))]
    pub opacity: f32,
}

/// A WGSL file defining `shade`.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Shader {
    pub file: String,
    /// A png, jpg or gif the shader reads with `src(uv)`.
    pub source: Option<String>,
    #[serde(default)]
    pub fit: Fit,
    #[serde(default = "one")]
    #[schemars(range(min = 0, max = 1))]
    pub opacity: f32,
}

/// A picture, or the layers below, redrawn as characters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Ascii {
    /// A png, jpg or gif. Default: the layers below.
    pub source: Option<String>,
    #[serde(default)]
    pub fit: Fit,
    #[serde(default = "one")]
    #[schemars(range(min = 0, max = 1))]
    pub opacity: f32,
    /// Characters from dark to bright.
    #[serde(default = "charset")]
    #[schemars(length(min = 2, max = MAX_CHARSET))]
    pub charset: String,
    /// Character height in points.
    #[serde(default = "cell")]
    #[schemars(range(min = 4, max = 96))]
    pub cell: f32,
    /// One color or a palette from dark to bright. Default: the picture's own colors.
    pub color: Option<AsciiColor>,
    /// Draw `| / - \` along outlines.
    #[serde(default)]
    pub edges: bool,
    /// How much of the layers below shows between characters. Default: 1 with a source, 0
    /// without.
    #[schemars(range(min = 0, max = 1))]
    pub under: Option<f32>,
    /// A monospace font file. Default: the system monospace.
    pub font: Option<String>,
}

fn one() -> f32 {
    1.0
}

fn charset() -> String {
    " .:-=+*#%@".into()
}

fn cell() -> f32 {
    12.0
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum AsciiColor {
    One(#[schemars(with = "String")] Color),
    Palette(#[schemars(with = "Vec<String>", length(min = 2, max = 8))] Vec<Color>),
}

#[derive(Debug, Default, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Fit {
    #[default]
    Cover,
    Contain,
    Stretch,
}

/// A theme folder, or a theme's name in one of `ROOTS`.
pub fn find(name: &str) -> PathBuf {
    let path = PathBuf::from(name);
    if path.join(FILE).is_file() || name.contains('/') {
        return path;
    }
    ROOTS
        .iter()
        .map(|root| Path::new(root).join(name))
        .find(|dir| dir.join(FILE).is_file())
        .unwrap_or(path)
}

/// Starts a theme at `dir` as a copy of the one at `from`.
pub fn copy(from: &Path, dir: &Path) -> Result<()> {
    if dir.exists() {
        return Err(Error::Theme(format!("{} already exists", dir.display())));
    }
    std::fs::create_dir_all(dir).map_err(io(dir))?;
    for entry in std::fs::read_dir(from).map_err(io(from))? {
        let entry = entry.map_err(io(from))?;
        std::fs::copy(entry.path(), dir.join(entry.file_name())).map_err(io(&entry.path()))?;
    }
    Ok(())
}

impl Theme {
    pub fn load(dir: &Path) -> Result<Theme> {
        let path = dir.join(FILE);
        let text = files::read_to_string(&path).map_err(io(&path))?;
        let mut theme: Theme = toml::from_str(&text).map_err(|source| Error::Toml { path, source })?;
        theme.dir = dir.to_path_buf();
        theme.validate()?;
        Ok(theme)
    }

    /// Plain, with no files: shown when the configured theme can't load.
    pub fn fallback() -> Theme {
        Theme {
            version: VERSION,
            name: "fallback".into(),
            ui: Ui::default(),
            effects: Effects::default(),
            layers: vec![],
            dir: PathBuf::new(),
        }
    }

    pub fn path(&self, file: &str) -> PathBuf {
        self.dir.join(file)
    }

    /// The files it names: its font, then its layers' shaders, pictures and fonts.
    pub fn files(&self) -> impl Iterator<Item = &str> {
        let layers = self.layers.iter().flat_map(|layer| match layer {
            Layer::Image(l) => [Some(l.source.as_str()), None],
            Layer::Shader(l) => [Some(l.file.as_str()), l.source.as_deref()],
            Layer::Ascii(l) => [l.source.as_deref(), l.font.as_deref()],
        });
        let font = self.ui.font.as_ref().map(|f| f.file.as_str());
        font.into_iter().chain(layers.flatten())
    }

    /// The picture or GIF its lowest layer that draws one draws.
    pub fn picture(&self) -> Option<&str> {
        self.layers.iter().find_map(|layer| match layer {
            Layer::Image(l) => Some(l.source.as_str()),
            Layer::Shader(l) => l.source.as_deref(),
            Layer::Ascii(l) => l.source.as_deref(),
        })
    }

    /// What it says it is: the comment at the top of its theme.toml, up to the first full stop.
    pub fn description(dir: &Path) -> Option<String> {
        let text = files::read_to_string(&dir.join(FILE)).ok()?;
        let lines = text.lines().skip_while(|l| l.starts_with("#:"));
        let comment: Vec<_> = lines.map_while(|l| l.strip_prefix('#')).map(str::trim).collect();
        let first = comment.join(" ");
        let first = first.split(". ").next()?.trim().trim_end_matches('.');
        (!first.is_empty()).then(|| first.to_string())
    }

    fn validate(&self) -> Result<()> {
        let invalid = |e: String| Err(Error::Theme(e));
        if self.version != VERSION {
            return invalid(format!(
                "version {} isn't supported; this lychgate reads version {VERSION}",
                self.version
            ));
        }
        for (i, layer) in self.layers.iter().enumerate() {
            let Layer::Ascii(a) = layer else { continue };
            let at = |e: &str| invalid(format!("layer {}: {e}", i + 1));
            if !(2..=MAX_CHARSET).contains(&a.charset.chars().count()) {
                return at(&format!("charset has 2 to {MAX_CHARSET} characters"));
            }
            if !(4.0..=96.0).contains(&a.cell) {
                return at("cell must be 4 to 96");
            }
            if let Some(AsciiColor::Palette(p)) = &a.color
                && !(2..=MAX_PALETTE).contains(&p.len())
            {
                return at(&format!("a palette has 2 to {MAX_PALETTE} colors"));
            }
        }
        Ok(())
    }
}

pub fn schema() -> String {
    serde_json::to_string_pretty(&schemars::schema_for!(Theme)).expect("schema serializes") + "\n"
}
