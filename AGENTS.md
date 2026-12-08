# Agents

Overview and install: `README.md`.

## Layout

- `src/lib.rs`: testable core (`login.rs` state machine, `config.rs` for `/etc/lychgate/config.toml`, `theme.rs`, `layers.rs`, `uniforms.rs`). Without `GREETD_SOCK`, it uses a dev login (`lychgate`).
- `src/app/`: Rune UI and wgpu backdrop renderer. `app::run` gathers config, theme and sessions from the machine; `app::start` builds the screen from them.
- `web/`: the browser demo, a separate crate bundling the themes; `web/build.sh` builds it into `web/dist`. Keep unix-only code and dependencies behind `cfg(unix)` so the library still builds for `wasm32`.
- Themes: `themes/` (bundled) and `docs/showcase/` (examples). Schema: `docs/theme.schema.json`. Shader API: `src/shaders/prelude.wgsl`.

## Commands

- `cargo test`: checks theme fallback, `docs/theme.schema.json`, bundled and showcase themes, effects, and WGSL uniform layouts.
- `cargo fmt` and `cargo clippy --all-targets -- -D warnings`: checked in CI.
- Themes: `lychgate new <dir>`, `lychgate check <dir>`, and snapshots via `cargo run -- --theme <dir> --snap out.png --scene fail --at 0.2 --size 1280x800` (scenes: `typing`, `fail`, `success`, `locks`).
- Re-render gallery WebPs after visual changes: `scripts/previews.sh` (writes `docs/gallery/*.webp`, shown in `README.md` and `docs/themes.md`).
- Brand art: `python3 scripts/brand.py` redraws `docs/brand/*.svg` (README banner, portfolio slides) from Candlewake's shader math.

## Notes

- Rune is pinned to a `dev` rev; bump it with its `[patch.crates-io]` lines (`rune check`). App docs: Rune's `crates/rune/README.md` and `examples/`.
- The form stays sober and monospace; themes bring the spectacle.
