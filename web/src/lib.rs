//! Lychgate's login screen in the browser: the bundled and showcase themes, a made-up machine, and
//! the development login (password `lychgate`). `?theme=<folder>` picks the theme.

use std::io;
use std::path::Path;

use include_dir::{Dir, include_dir};
#[cfg(target_arch = "wasm32")]
use lychgate::app::{self, Machine};
use lychgate::config::Config;
#[cfg(target_arch = "wasm32")]
use lychgate::greetd::Backend;
#[cfg(target_arch = "wasm32")]
use lychgate::system::{Last, Session};
use lychgate::{assets, files, layers};

static THEMES: [Dir; 2] = [
    include_dir!("$CARGO_MANIFEST_DIR/../themes"),
    include_dir!("$CARGO_MANIFEST_DIR/../docs/showcase"),
];
/// The ascii layers' font when a theme names none: browsers don't share the system's.
const MONO: &[u8] = include_bytes!("../assets/mono.ttf");
pub const DEFAULT_THEME: &str = "candlewake";

/// Reads from the bundle, for `files::set_reader`.
pub fn read(path: &Path) -> io::Result<Vec<u8>> {
    if path == Path::new(assets::BUNDLED_MONO) {
        return Ok(MONO.to_vec());
    }
    THEMES
        .iter()
        .find_map(|dir| dir.get_file(path))
        .map(|file| file.contents().to_vec())
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "not in the demo"))
}

/// The bundled themes' folders, for the page's picker.
#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen)]
pub fn themes() -> Vec<String> {
    THEMES
        .iter()
        .flat_map(|dir| dir.dirs())
        .map(|theme| theme.path().display().to_string())
        .collect()
}

pub fn open(name: &str, config: &Config) -> layers::Opened {
    files::set_reader(read);
    layers::open(Path::new(name), &config.params(name))
}

#[cfg(target_arch = "wasm32")]
fn machine() -> Machine {
    let session = |id: &str, name: &str| Session {
        id: id.into(),
        name: name.into(),
        exec: String::new(),
        desktops: String::new(),
    };
    Machine {
        host: "lychgate".into(),
        sessions: vec![
            session("gnome", "GNOME"),
            session("hyprland", "Hyprland"),
            session("sway", "Sway"),
        ],
        last: Last {
            user: Some("ada".into()),
            session: None,
        },
    }
}

/// The theme `?theme=` picks, else the default.
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn theme() -> String {
    let search = web_sys::window()
        .and_then(|w| w.location().search().ok())
        .unwrap_or_default();
    let name = search
        .trim_start_matches('?')
        .split('&')
        .find_map(|kv| kv.strip_prefix("theme="));
    themes()
        .into_iter()
        .find(|t| Some(t.as_str()) == name)
        .unwrap_or_else(|| DEFAULT_THEME.into())
}

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen(start)]
pub fn start() {
    let name = theme();
    let config = Config::default();
    let opened = open(&name, &config);
    app::start(config, Backend::Dev, machine(), opened, true, None).run();
}
