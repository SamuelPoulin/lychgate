//! A theme's layers made ready to draw: each a WGSL module with its picture and options loaded,
//! compiled ahead so a broken theme is caught before it can blank the login screen.

use std::path::Path;

use ab_glyph::FontVec;

use crate::assets::{self, Frames};
use crate::config::Params;
use crate::error::{Error, Result, io};
use crate::files;
use crate::theme::{AsciiColor, Fail, Fit, Layer, Success, Theme};

const PRELUDE: &str = include_str!("shaders/prelude.wgsl");
const LAYER: &str = include_str!("shaders/layer.wgsl");
const IMAGE: &str = include_str!("shaders/image.wgsl");
const ASCII: &str = include_str!("shaders/ascii.wgsl");
pub const BLIT: &str = include_str!("shaders/blit.wgsl");

/// One full-screen pass: a `shade` function and what it reads.
pub struct Pass {
    /// What errors call it: the theme's shader file, or a built-in's name.
    pub label: String,
    /// The WGSL defining `shade`.
    pub body: String,
    pub source: Option<Frames>,
    /// Whether the shader may read its source below full size (`src_lod`), so it needs mipmaps.
    pub mipmapped: bool,
    pub fit: Fit,
    pub opacity: f32,
    pub ascii: Option<Ascii>,
    /// Whether it changes on its own, so it needs frames while the screen is live.
    pub animated: bool,
    /// Values for the `override` constants it declares.
    pub constants: Vec<(String, f64)>,
}

/// The ascii shader's options.
pub struct Ascii {
    /// The charset, then the edge glyphs.
    pub chars: Vec<char>,
    /// How many of `chars` are the charset.
    pub glyphs: u32,
    pub font: FontVec,
    pub cell: f32,
    pub color: Option<AsciiColor>,
    pub edges: bool,
    /// Whether it reads the layers below rather than a source.
    pub below: bool,
    pub under: f32,
}

impl Pass {
    /// The full module: `body` first, so its line numbers are the module's.
    pub fn wgsl(&self) -> String {
        format!("{}\n{PRELUDE}\n{LAYER}", self.body)
    }

    fn builtin(label: &str, body: &str) -> Pass {
        Pass {
            label: label.into(),
            body: body.into(),
            source: None,
            mipmapped: true,
            fit: Fit::Cover,
            opacity: 1.0,
            ascii: None,
            animated: false,
            constants: vec![],
        }
    }

    fn new(theme: &Theme, layer: &Layer, params: &Params) -> Result<Pass> {
        let source = |file: &Option<String>| file.as_deref().map(|f| Frames::load(&theme.path(f))).transpose();
        let mut pass = match layer {
            Layer::Image(l) => {
                let source = Frames::load(&theme.path(&l.source))?;
                Pass {
                    animated: source.animated(),
                    source: Some(source),
                    mipmapped: false,
                    fit: l.fit,
                    opacity: l.opacity,
                    ..Pass::builtin("image", IMAGE)
                }
            }
            Layer::Shader(l) => {
                let path = theme.path(&l.file);
                let body = files::read_to_string(&path).map_err(io(&path))?;
                Pass {
                    label: l.file.clone(),
                    body,
                    source: source(&l.source)?,
                    mipmapped: true,
                    fit: l.fit,
                    opacity: l.opacity,
                    ascii: None,
                    animated: true,
                    constants: vec![],
                }
            }
            Layer::Ascii(l) => {
                let source = source(&l.source)?;
                let ascii = Ascii {
                    chars: l.charset.chars().chain(assets::EDGE_GLYPHS).collect(),
                    glyphs: l.charset.chars().count() as u32,
                    font: match &l.font {
                        Some(file) => assets::load_font(&theme.path(file))?,
                        None => assets::system_mono()?,
                    },
                    cell: l.cell,
                    color: l.color.clone(),
                    edges: l.edges,
                    below: source.is_none(),
                    under: l
                        .under
                        .unwrap_or(if source.is_some() { 1.0 } else { 0.0 })
                        .clamp(0.0, 1.0),
                };
                Pass {
                    animated: source.as_ref().is_some_and(Frames::animated),
                    source,
                    fit: l.fit,
                    opacity: l.opacity,
                    ascii: Some(ascii),
                    ..Pass::builtin("ascii", ASCII)
                }
            }
        };
        let (module, info) = pass.parse()?;
        pass.constants = module
            .overrides
            .iter()
            .filter_map(|(_, o)| o.name.as_ref())
            .filter_map(|name| params.get(name).map(|v| (name.clone(), *v)))
            .collect();
        pass.check_constants(&module, &info)?;
        Ok(Pass {
            opacity: pass.opacity.clamp(0.0, 1.0),
            ..pass
        })
    }

    /// Parses and validates the WGSL as the GPU will see it.
    pub fn compile(&self) -> Result<()> {
        let (module, info) = self.parse()?;
        self.check_constants(&module, &info)
    }

    fn parse(&self) -> Result<(naga::Module, naga::valid::ModuleInfo)> {
        let wgsl = self.wgsl();
        let lines = self.body.lines().count() as u32;
        let error = |loc: Option<naga::SourceLocation>, message: String| Error::Shader {
            file: self.label.clone(),
            at: loc
                .filter(|l| l.line_number <= lines)
                .map(|l| (l.line_number, l.line_position)),
            message,
        };
        let module =
            naga::front::wgsl::parse_str(&wgsl).map_err(|e| error(e.location(&wgsl), e.message().to_string()))?;
        let info = naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::default(),
        )
        .validate(&module)
        .map_err(|e| {
            let causes = std::iter::successors(Some(e.as_inner() as &dyn std::error::Error), |e| e.source());
            error(
                e.location(&wgsl),
                causes.map(|c| c.to_string()).collect::<Vec<_>>().join(": "),
            )
        })?;
        Ok((module, info))
    }

    /// Refuses `constants` that don't suit their overrides, as the GPU would.
    fn check_constants(&self, module: &naga::Module, info: &naga::valid::ModuleInfo) -> Result<()> {
        let constants: naga::back::PipelineConstants = self.constants.iter().cloned().collect();
        naga::back::pipeline_constants::process_overrides(module, info, None, &constants).map_err(|e| {
            Error::Shader {
                file: self.label.clone(),
                at: None,
                message: format!("params: {e}"),
            }
        })?;
        Ok(())
    }
}

/// The built-in success and failure effects, drawn over every layer.
pub fn effects(theme: &Theme) -> Vec<Pass> {
    let fail = match theme.effects.fail {
        Fail::None => None,
        Fail::Glitch => Some(("glitch", include_str!("shaders/effects/glitch.wgsl"))),
        Fail::Flash => Some(("flash", include_str!("shaders/effects/flash.wgsl"))),
    };
    let success = match theme.effects.success {
        Success::None => None,
        Success::Dissolve => Some(("dissolve", include_str!("shaders/effects/dissolve.wgsl"))),
        Success::Crt => Some(("crt", include_str!("shaders/effects/crt.wgsl"))),
        Success::Fade => Some(("fade", include_str!("shaders/effects/fade.wgsl"))),
    };
    fail.into_iter()
        .chain(success)
        .map(|(label, body)| Pass::builtin(label, body))
        .collect()
}

/// The theme at `dir` and its layers with `params` set, or why it can't show.
pub fn load(dir: &Path, params: &Params) -> Result<(Theme, Vec<Pass>)> {
    let theme = Theme::load(dir)?;
    if let Some(font) = &theme.ui.font {
        assets::load_font(&theme.path(&font.file)).map_err(|e| Error::Theme(format!("ui.font: {e}")))?;
    }
    let passes = theme
        .layers
        .iter()
        .enumerate()
        .map(|(i, layer)| {
            Pass::new(&theme, layer, params).map_err(|e| Error::Layer {
                index: i + 1,
                source: Box::new(e),
            })
        })
        .collect::<Result<Vec<_>>>()?;
    let set = |name: &String| passes.iter().any(|p| p.constants.iter().any(|(n, _)| n == name));
    if let Some(name) = params.keys().find(|name| !set(name)) {
        return Err(Error::Theme(format!(
            "params: no layer's shader declares `override {name}`"
        )));
    }
    Ok((theme, passes))
}

/// A theme, ready to show.
pub struct Opened {
    pub theme: Theme,
    /// The theme's layers, then its effects.
    pub passes: Vec<Pass>,
    /// Why the theme asked for isn't showing.
    pub error: Option<Error>,
}

impl Opened {
    pub fn animated(&self) -> bool {
        self.passes.iter().any(|p| p.animated)
    }
}

/// A login screen must always show: a theme that can't load falls back to a plain one.
pub fn open(dir: &Path, params: &Params) -> Opened {
    let (theme, mut passes, error) = match load(dir, params) {
        Ok((theme, passes)) => (theme, passes, None),
        Err(e) => (Theme::fallback(), vec![], Some(e)),
    };
    passes.extend(effects(&theme));
    Opened { theme, passes, error }
}
