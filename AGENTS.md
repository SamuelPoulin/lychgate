# Agents

Overview and install: `README.md`.

## Layout

- `src/lib.rs`: testable core (`login.rs` state machine, `config.rs` for `/etc/lychgate/config.toml`, `theme.rs`, `layers.rs`, `uniforms.rs`). Without `GREETD_SOCK`, it uses a dev login (`lychgate`).
- `src/app/`: Rune UI and wgpu backdrop renderer. `app::run` gathers config, theme and sessions from the machine; `app::start` builds the screen from them.
- `src/app/settings/`: the settings window (`lychgate settings`): `view.rs` the layout, `look.rs` its colours (tinted by the theme on show, light or dark as the desktop is), `builder.rs` themes made from a picture or GIF, `stills.rs` the rail's cached stills, `helper.rs` the pkexec call.
- `src/install.rs` and `src/bin/lychgate-helper.rs`: what Apply runs as root through pkexec. It takes a batch on stdin, checks it as greetd's user with `lychgate check --config … --id …`, then swaps it in, keeping what it replaced in `/etc/lychgate/.previous` for `lychgate rollback`.
- `data/`: the desktop entry, AppStream metainfo, icon, polkit action and KDE System Settings entry; `scripts/install.sh` installs them.
- `web/`: the browser demo, a separate crate bundling the themes; `web/build.sh` builds it into `web/dist`. Keep unix-only code and dependencies behind `cfg(unix)` so the library still builds for `wasm32`.
- Themes: `themes/` (bundled) and `docs/showcase/` (examples). Schema: `docs/theme.schema.json`. Shader API: `src/shaders/prelude.wgsl`.

## Commands

- `cargo test`: checks theme fallback, `docs/theme.schema.json`, bundled and showcase themes, effects, and WGSL uniform layouts.
- `cargo fmt` and `cargo clippy --all-targets -- -D warnings`: checked in CI.
- Themes: `lychgate new <dir>`, `lychgate check <dir>`, and snapshots via `cargo run -- --theme <dir> --snap out.png --scene fail --at 0.2 --size 1280x800` (scenes: `typing`, `fail`, `success`, `locks`).
- The settings window headless: `cargo run -- settings --snap out.png --scene builder --at 2.5` (scenes: `typing`, `wrong`, `right`, `candlewake`, `hagstone`, `builder-empty`, `builder`, `builder-picture`, `added`; add Rune's `--theme light` for the light look, and `--glass` to draw it as on a desktop that blurs behind it, see-through with rounded corners, for compositing over a blurred wallpaper). Its stills cache in `$XDG_CACHE_HOME/lychgate`; Apply never runs headless.
- Re-render gallery WebPs after visual changes: `scripts/previews.sh` (writes `docs/gallery/*.webp`, shown in `README.md` and `docs/themes.md`).
- Brand art: `python3 scripts/brand.py` redraws `docs/brand/*.svg` (README banner, portfolio slides) and the app icon in `data/` from Candlewake's shader math.

## Notes

- Rune is pinned to a `dev` rev; bump both `rune` lines in `Cargo.toml` together (it needs no `[patch.crates-io]`). App docs: Rune's `crates/rune/README.md` and `examples/`.
- The form stays sober and monospace; themes bring the spectacle.
