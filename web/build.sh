#!/bin/sh
# Builds the web demo into web/dist, as Rune's scripts/web-build.sh does, without needing Python.
# Fetches the wasm-bindgen CLI matching Cargo.lock when it isn't installed. Serve it with
# `caddy run --config web/Caddyfile --adapter caddyfile` (port 8080, or $PORT). On Dokploy with
# Railpack: RAILPACK_PACKAGES=caddy, RAILPACK_BUILD_CMD=web/build.sh, and that as RAILPACK_START_CMD.
set -eu
cd "$(dirname "$0")/.."

out=web/dist
version=$(sed -n '/^name = "wasm-bindgen"$/{n;s/^version = "\(.*\)"$/\1/p;}' Cargo.lock)
if command -v rustup >/dev/null; then
    rustup target add wasm32-unknown-unknown
fi
if ! wasm-bindgen --version 2>/dev/null | grep -qx "wasm-bindgen $version"; then
    dir=target/wasm-bindgen-$version
    if [ ! -x "$dir/wasm-bindgen" ]; then
        mkdir -p "$dir"
        curl -fsSL "https://github.com/wasm-bindgen/wasm-bindgen/releases/download/$version/wasm-bindgen-$version-x86_64-unknown-linux-musl.tar.gz" |
            tar xz -C "$dir" --strip-components 1
    fi
    PATH=$PWD/$dir:$PATH
fi

cargo build -p lychgate-web --profile web --target wasm32-unknown-unknown
rm -rf "$out"
wasm-bindgen --target web --out-dir "$out" --out-name app --remove-name-section --no-typescript \
    target/wasm32-unknown-unknown/web/lychgate_web.wasm
cp web/index.html "$out/"
# Rune draws its first frame with cut-down Inter and fetches the full faces from beside app.js.
rune=$(cargo metadata --format-version 1 | grep -o '"manifest_path":"[^"]*/crates/rune/Cargo.toml"' | head -1 | cut -d'"' -f4)
cp "$(dirname "$rune")"/assets/web/Inter-*.ttf "$out/"
ls -l "$out"
