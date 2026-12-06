//! The system's choices, in `/etc/lychgate/config.toml`. It's system-wide because the greeter
//! runs before anyone has logged in.

use std::path::Path;

use serde::Deserialize;

use crate::error::{Error, Result};

pub const FILE: &str = "/etc/lychgate/config.toml";

#[derive(Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Config {
    /// A theme's name, looked up in `/etc/lychgate/themes` then the bundled ones, or a folder.
    pub theme: String,
    /// How much bigger to draw everything. Default: from the screen's resolution.
    pub scale: Option<f32>,
    /// F1. `loginctl` works with systemd and elogind.
    pub poweroff: Vec<String>,
    /// F2.
    pub reboot: Vec<String>,
}

impl Default for Config {
    fn default() -> Self {
        let loginctl = |verb: &str| vec!["loginctl".into(), verb.into()];
        Config {
            theme: "candlewake".into(),
            scale: None,
            poweroff: loginctl("poweroff"),
            reboot: loginctl("reboot"),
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

    /// No file is the defaults.
    pub fn load() -> Result<Config> {
        match std::fs::read_to_string(FILE) {
            Ok(text) => Config::parse(&text),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Config::default()),
            Err(source) => Err(Error::Io {
                path: Path::new(FILE).into(),
                source,
            }),
        }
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
}
