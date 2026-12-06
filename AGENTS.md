# Agents

Overview and install: `README.md`.

## Layout

- `src/lib.rs`: testable core — `login.rs` (state machine), `config.rs` (`/etc/lychgate/config.toml`), `theme.rs`, `layers.rs`, `uniforms.rs`. Without `GREETD_SOCK`, runs with a dev login (`lychgate`).
- `src/app/`: Rune UI and wgpu backdrop renderer.
- Themes: `themes/` (bundled) and `docs/showcase/` (examples). Schema: `docs/theme.schema.json`. Shader API: `src/shaders/prelude.wgsl`.

## Commands

- `cargo test`: guards theme fallback, `docs/theme.schema.json`, bundled/showcase themes, effects, and WGSL uniform layouts.
- `cargo fmt` and `cargo clippy --all-targets -- -D warnings`: CI checks both.
- Theme workflow: `lychgate new <dir>`, `lychgate check <dir>`, and visual snapshots with `cargo run -- --theme <dir> --snap out.png --scene fail --at 0.2 --size 1280x800` (scenes: `typing`, `fail`, `success`, `locks`).
- Re-render gallery previews after visual changes: `scripts/previews.sh` (updates `docs/gallery/*.webp`, shown in `README.md`).

## Notes

- Rune is pinned to a `dev` rev; bump it with its `[patch.crates-io]` lines (`rune check`). App docs: Rune's `crates/rune/README.md` and `examples/`.
- The form stays sober and monospace; themes bring the spectacle.
