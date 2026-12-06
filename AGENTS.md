# Agents

What it is: `README.md`. Theme format: `docs/themes.md`.

Layout: the library (`src/lib.rs`) holds everything testable, with `login.rs` the login screen as a state machine; `src/app` draws it with Rune. Without `GREETD_SOCK` it uses a dev login. Install: `docs/install.md`.

## Commands

- `cargo test`: also guards the theme fallback, the schema in `docs/`, every bundled theme, every effect, and that the uniform structs match their WGSL.
- `cargo fmt` and `cargo clippy --all-targets -- -D warnings`: CI checks both.
- Look at what you changed: `cargo run -- --snap out.png --scene fail --at 0.2 --size 1280x800` (scenes: `typing`, `fail`, `success`, `locks`).
- After visual changes, re-render the gallery: `scripts/previews.sh` (stills and videos in `docs/gallery`, shown by `themes/README.md`).

## Notes

- Rune is pinned to a `dev` rev; bump it with its `[patch.crates-io]` lines (`rune check`). App docs: Rune's `crates/rune/README.md` and `examples/`.
- The form stays sober and monospace; themes bring the spectacle.
