use std::io;
use std::path::{Path, PathBuf};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{}: {source}", path.display())]
    Io { path: PathBuf, source: io::Error },
    #[error("{}: {source}", path.display())]
    Toml { path: PathBuf, source: toml::de::Error },
    #[error("{}: {source}", path.display())]
    Image { path: PathBuf, source: image::ImageError },
    /// A file that reads but can't be used: a broken font, a GIF too big.
    #[error("{}: {reason}", path.display())]
    File { path: PathBuf, reason: String },
    /// A theme that parses but breaks a rule.
    #[error("{0}")]
    Theme(String),
    /// `line` and `column` are in `file` when the error is in it.
    #[error("{file}:{}{message}", at.map_or(" ".into(), |(l, c)| format!("{l}:{c}: ")))]
    Shader {
        file: String,
        at: Option<(u32, u32)>,
        message: String,
    },
    #[error("layer {index}: {source}")]
    Layer { index: usize, source: Box<Error> },
    #[error("{command}: {reason}")]
    Command { command: String, reason: String },
    #[error("no system monospace font; set `font` on the ascii layer")]
    NoMonospace,
}

pub type Result<T, E = Error> = std::result::Result<T, E>;

/// For `map_err`: an IO error about `path`.
pub(crate) fn io(path: &Path) -> impl FnOnce(io::Error) -> Error {
    let path = path.to_path_buf();
    move |source| Error::Io { path, source }
}
