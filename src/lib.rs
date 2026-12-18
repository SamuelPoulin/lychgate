//! Lychgate without a window: themes, the login state machine, greetd, and the system it runs on.
//! The app in `src/app` draws it with Rune.

#![forbid(unsafe_code)]

pub mod app;
pub mod assets;
pub mod config;
pub mod cursor;
mod error;
pub mod files;
pub mod greetd;
#[cfg(unix)]
pub mod install;
pub mod keyboard;
pub mod layers;
pub mod login;
pub mod system;
pub mod theme;
pub mod uniforms;

pub use error::{Error, Result};
