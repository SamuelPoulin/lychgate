#![forbid(unsafe_code)]

mod app;

use std::os::unix::process::CommandExt;
use std::path::PathBuf;

use anyhow::Context;
use clap::{Parser, Subcommand};
use lychgate::config::Config;
use lychgate::{cursor, keyboard, layers, theme};

#[derive(Parser)]
#[command(version, about, args_conflicts_with_subcommands = true)]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
    /// A theme's name or folder. Default: the one in /etc/lychgate/config.toml.
    #[arg(long)]
    theme: Option<String>,
    /// Rune's flags, after --theme: e.g. `--snap out.png --scene fail --at 1.5` previews
    /// headless (scenes: typing, fail, success, locks).
    #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
    rune: Vec<String>,
}

#[derive(Subcommand)]
enum Command {
    /// Run as greetd's greeter: in cage, with the system's keyboard layout.
    Greet,
    /// Check a theme: its config, files and shaders, with its params from /etc/lychgate/config.toml.
    Check { theme: String },
    /// Start a theme in DIR, as a copy of a bundled one.
    New { dir: PathBuf },
    /// Print theme.toml's JSON Schema.
    Schema,
}

/// The bundled theme `lychgate new` copies.
const STARTER: &str = "rushlight";

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    match cli.command {
        None => app::run(cli.theme, cli.rune),
        Some(Command::Greet) => {
            let me = std::env::current_exe().context("finding lychgate")?;
            let runtime = std::env::var_os("XDG_RUNTIME_DIR").map_or_else(std::env::temp_dir, PathBuf::from);
            let cursors = runtime.join("lychgate-cursors");
            cursor::write(&cursors).context("writing the invisible cursor")?;
            let err = std::process::Command::new("cage")
                .args(["-s", "--"])
                .arg(me)
                .envs(keyboard::Keymap::system().env())
                .env("XCURSOR_PATH", &cursors)
                .exec();
            Err(err).context("starting cage")
        }
        Some(Command::Check { theme }) => {
            let params = Config::load()?.params(&theme);
            let (theme, passes) = layers::load(&theme::find(&theme), &params)?;
            println!("{}: ok ({} layers)", theme.name, passes.len());
            Ok(())
        }
        Some(Command::New { dir }) => {
            theme::copy(&theme::find(STARTER), &dir)?;
            println!("created {}", dir.display());
            Ok(())
        }
        Some(Command::Schema) => {
            print!("{}", theme::schema());
            Ok(())
        }
    }
}
