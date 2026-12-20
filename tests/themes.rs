use std::path::Path;

use lychgate::assets::{Frames, MAX_FRAMES, MAX_SIDE};
use lychgate::config::{Config, Params};
use lychgate::layers;
use lychgate::theme::{self, Effects, Fail, Success, Theme};
use tempfile::TempDir;

/// A theme folder holding `theme.toml` and the given files.
fn theme(toml: &str, files: &[(&str, &str)]) -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join(theme::FILE),
        format!("version = 1\nname = \"test\"\n{toml}"),
    )
    .unwrap();
    for (name, text) in files {
        std::fs::write(dir.path().join(name), text).unwrap();
    }
    dir
}

fn error(dir: &Path) -> String {
    layers::load(dir, &Params::new())
        .err()
        .expect("the theme is refused")
        .to_string()
}

#[test]
fn every_bundled_theme_loads() {
    for dir in std::fs::read_dir("themes")
        .unwrap()
        .flatten()
        .filter(|e| e.path().is_dir())
    {
        layers::load(&dir.path(), &Params::new()).unwrap_or_else(|e| panic!("{}: {e}", dir.path().display()));
    }
}

#[test]
fn a_new_theme_loads() {
    let dir = tempfile::tempdir().unwrap();
    let new = dir.path().join("mine");
    theme::copy(&theme::find("rushlight"), &new).unwrap();
    layers::load(&new, &Params::new()).unwrap();
    assert!(
        theme::copy(&theme::find("rushlight"), &new).is_err(),
        "it won't overwrite"
    );
}

#[test]
fn mistakes_say_what_is_wrong() {
    assert!(error(theme("[ui]\ntext = \"reddish\"\n", &[]).path()).contains("text"));
    assert!(error(theme("[[layer]]\ntype = \"shader\"\nfile = \"gone.wgsl\"\n", &[]).path()).contains("gone.wgsl"));
    assert!(
        error(
            theme(
                "[[layer]]\ntype = \"ascii\"\ncolor = [\"#000\", \"#111\"]\ncel = 4\n",
                &[]
            )
            .path()
        )
        .contains("cel")
    );
    assert!(
        error(
            theme(
                "[[layer]]\ntype = \"image\"\nsource = \"x.png\"\ncharset = \"ab\"\n",
                &[]
            )
            .path()
        )
        .contains("charset")
    );
    assert!(error(theme("[[layer]]\ntype = \"ascii\"\ncolor = [\"#000\"]\n", &[]).path()).contains("palette"));
    assert!(error(theme("[ui.font]\nfile = \"gone.ttf\"\nfamily = \"Gone\"\n", &[]).path()).contains("gone.ttf"));
    let old = tempfile::tempdir().unwrap();
    std::fs::write(old.path().join(theme::FILE), "version = 0\nname = \"old\"\n").unwrap();
    assert!(error(old.path()).contains("version 0"));
}

#[test]
fn a_shader_error_points_at_its_own_file_and_line() {
    let wgsl = "\n\nfn shade(uv: vec2<f32>, px: vec2<f32>) -> vec4<f32> { return nope; }\n";
    let dir = theme(
        "[[layer]]\ntype = \"shader\"\nfile = \"bg.wgsl\"\n",
        &[("bg.wgsl", wgsl)],
    );
    let err = error(dir.path());
    assert!(err.starts_with("layer 1: bg.wgsl:3:") && err.contains("nope"), "{err}");
}

#[test]
fn a_broken_theme_falls_back_and_says_why() {
    let dir = theme(
        "[[layer]]\ntype = \"shader\"\nfile = \"bg.wgsl\"\n",
        &[("bg.wgsl", "fn shade() {}")],
    );
    let opened = layers::open(dir.path(), &Params::new());
    assert_eq!(opened.theme.name, "fallback");
    assert!(opened.error.unwrap().to_string().contains("bg.wgsl"));
}

#[test]
fn params_set_a_shaders_overrides_and_must_suit_them() {
    let wgsl = "override SIZE: f32 = 1.0;\noverride COUNT: u32 = 1u;\n\
        fn shade(uv: vec2<f32>, px: vec2<f32>) -> vec4<f32> { return vec4<f32>(SIZE * f32(COUNT)); }\n";
    let dir = theme(
        "[[layer]]\ntype = \"shader\"\nfile = \"bg.wgsl\"\n",
        &[("bg.wgsl", wgsl)],
    );
    let load = |toml: &str| {
        let params = Config::parse(&format!("[params.test]\n{toml}")).unwrap().params("test");
        layers::load(dir.path(), &params).map(|(_, passes)| passes)
    };
    assert_eq!(load("SIZE = 2").unwrap()[0].constants, [("SIZE".to_string(), 2.0)]);
    assert!(load("").unwrap()[0].constants.is_empty());
    let unknown = load("SIZ = 2").err().unwrap().to_string();
    assert!(unknown.contains("override SIZ"), "{unknown}");
    let unfit = load("COUNT = -1").err().unwrap().to_string();
    assert!(unfit.starts_with("layer 1: bg.wgsl: params:"), "{unfit}");
}

#[test]
fn every_effect_compiles() {
    for fail in [Fail::None, Fail::Glitch, Fail::Flash] {
        for success in [Success::None, Success::Dissolve, Success::Crt, Success::Fade] {
            let theme = Theme {
                effects: Effects { fail, success },
                ..Theme::fallback()
            };
            for pass in layers::effects(&theme) {
                pass.compile().unwrap_or_else(|e| panic!("{fail:?} {success:?}: {e}"));
            }
        }
    }
}

#[test]
fn the_published_schema_is_current() {
    let published = std::fs::read_to_string("docs/theme.schema.json").unwrap_or_default();
    assert!(
        published == theme::schema(),
        "run: cargo run -- schema > docs/theme.schema.json"
    );
}

#[test]
fn oversized_pictures_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let wide = dir.path().join("wide.png");
    image::RgbaImage::new(MAX_SIDE + 1, 1).save(&wide).unwrap();
    let err = Frames::load(&wide).err().unwrap().to_string();
    assert!(err.contains("larger than"), "{err}");

    let long = dir.path().join("long.gif");
    let mut gif = image::codecs::gif::GifEncoder::new(std::fs::File::create(&long).unwrap());
    let frames = (0..=MAX_FRAMES)
        .map(|i| image::Frame::new(image::RgbaImage::from_pixel(1, 1, image::Rgba([i as u8, 0, 0, 255]))));
    gif.encode_frames(frames).unwrap();
    drop(gif);
    let err = Frames::load(&long).err().unwrap().to_string();
    assert!(err.contains("frames"), "{err}");
}

#[test]
fn gif_frames_follow_their_delays_and_loop() {
    let f = Frames {
        width: 1,
        height: 1,
        frames: vec![vec![0; 4]; 2],
        delays_ms: vec![100, 200],
    };
    assert_eq!([f.frame_at(0.05), f.frame_at(0.15), f.frame_at(0.35)], [0, 1, 0]);
}

#[test]
fn a_theme_lists_its_shader_settings_with_defaults_and_notes() {
    let theme = lychgate::theme::Theme::load(std::path::Path::new("themes/hagstone")).unwrap();
    let found = lychgate::layers::overrides(&theme).unwrap();
    let names: Vec<_> = found.iter().map(|o| (o.name.as_str(), o.default)).collect();
    // As the shader writes them, so a value set back to its default is the default.
    assert_eq!(names, [("ROLL", Some(0.35)), ("TILT", Some(0.1))]);
    assert_eq!(found[0].note.as_deref(), Some("turns the picture on screen"));
    assert_eq!(found[1].note.as_deref(), Some("how far above the disk we look from"));
    let plain = lychgate::theme::Theme::load(std::path::Path::new("themes/plain")).unwrap();
    assert!(lychgate::layers::overrides(&plain).unwrap().is_empty());
}

#[test]
fn a_shader_binding_outside_the_prelude_is_refused() {
    // The GPU refuses the pipeline against the engine's fixed layout, and the login screen with it.
    let wgsl = "@group(2) @binding(0) var<uniform> extra: vec4<f32>;\n\
        fn shade(uv: vec2<f32>, px: vec2<f32>) -> vec4<f32> { return extra; }\n";
    let dir = theme(
        "[[layer]]\ntype = \"shader\"\nfile = \"bg.wgsl\"\n",
        &[("bg.wgsl", wgsl)],
    );
    assert!(
        layers::load(dir.path(), &Params::new()).is_err(),
        "check accepts @group(2)"
    );
}

#[test]
fn a_charset_too_long_for_the_glyph_atlas_is_refused() {
    // One glyph per pixel at least: 40000 is wider than GPUs allow a texture (32768 here).
    let charset = ".:".repeat(20_000);
    let dir = theme(&format!("[[layer]]\ntype = \"ascii\"\ncharset = \"{charset}\"\n"), &[]);
    assert!(
        layers::load(dir.path(), &Params::new()).is_err(),
        "check accepts 40000 characters"
    );
}
