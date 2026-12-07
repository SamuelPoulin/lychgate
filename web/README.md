# Web demo

Lychgate's login screen in the browser (WebGPU), with every bundled and showcase theme, a made-up machine and the development login (password `lychgate`). `?theme=<folder>` picks the theme.

```sh
web/build.sh                                   # writes web/dist
caddy run --config web/Caddyfile --adapter caddyfile   # http://localhost:8080
```

`build.sh` needs the `wasm32-unknown-unknown` target and downloads the `wasm-bindgen` CLI matching `Cargo.lock` if it isn't installed.

On Dokploy with Railpack, from the repo root:

```sh
RAILPACK_PACKAGES=caddy
RAILPACK_BUILD_CMD=web/build.sh
RAILPACK_START_CMD=caddy run --config web/Caddyfile --adapter caddyfile
```

`assets/mono.ttf` is IBM Plex Mono (`assets/mono-LICENSE.txt`), the ascii layers' font when a theme names none, since browsers don't share the system's.
