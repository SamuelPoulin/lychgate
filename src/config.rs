//! The system's choices, in `/etc/lychgate/config.toml`. It's system-wide because the greeter
//! runs before anyone has logged in.

use std::collections::BTreeMap;
use std::path::Path;

use serde::Deserialize;

use crate::error::{Error, Result};

pub const FILE: &str = "/etc/lychgate/config.toml";

/// A theme's settings: values for the `override` constants in its shaders, by name.
pub type Params = BTreeMap<String, f64>;

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Config {
    /// A theme's name, looked up in `/etc/lychgate/themes` then the bundled ones, or a folder.
    pub theme: String,
    /// How much bigger to draw everything. Default: from the screen's resolution.
    pub scale: Option<f32>,
    /// F1. On elogind, use `loginctl poweroff`.
    pub poweroff: Vec<String>,
    /// F2.
    pub reboot: Vec<String>,
    /// Settings by theme, as `theme` names it: `[params.hagstone]`, then `ROLL = -0.6`.
    pub params: BTreeMap<String, Params>,
}

impl Default for Config {
    fn default() -> Self {
        let systemctl = |verb: &str| vec!["systemctl".into(), verb.into()];
        Config {
            theme: "candlewake".into(),
            scale: None,
            poweroff: systemctl("poweroff"),
            reboot: systemctl("reboot"),
            params: BTreeMap::new(),
        }
    }
}

impl Config {
    pub fn parse(text: &str) -> Result<Config> {
        toml::from_str(text).map_err(|source| Error::Toml {
            path: FILE.into(),
            source,
        })
    }

    /// The config at `path`, else the system's. No file is the defaults.
    pub fn load(path: Option<&Path>) -> Result<Config> {
        let path = path.unwrap_or(Path::new(FILE));
        match std::fs::read_to_string(path) {
            Ok(text) => Config::parse(&text),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Config::default()),
            Err(source) => Err(Error::Io {
                path: path.into(),
                source,
            }),
        }
    }

    /// The settings for `theme`, as named in `theme` or `--theme`.
    pub fn params(&self, theme: &str) -> Params {
        self.params.get(theme).cloned().unwrap_or_default()
    }

    /// The UI's zoom on a screen `height` pixels tall that the compositor scales by `scale`:
    /// the configured one, else 1 per 1080 pixels when the compositor doesn't scale.
    pub fn zoom(&self, height: u32, scale: f64) -> f32 {
        match self.scale {
            Some(k) => k.clamp(0.5, 4.0),
            None if scale > 1.0 => 1.0,
            None => (height as f32 / 1080.0).round().max(1.0),
        }
    }

    /// How much bigger than auto the form is drawn on this screen.
    pub fn over_auto(&self, height: u32, scale: f64) -> f32 {
        self.zoom(height, scale) / Config::default().zoom(height, scale)
    }
}
