#!/bin/sh
# Renders every theme's and showcase's demo from docs/demo.json into docs/gallery, as the
# animated WebP the gallery shows. Needs ffmpeg and img2webp (libwebp's tools).
set -eu

cargo build --release
mkdir -p docs/gallery
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
for dir in themes/*/ docs/showcase/*/; do
    name=$(basename "$dir")
    rm -f "$tmp"/*
    target/release/lychgate --theme "$dir" --script docs/demo.json --video "$tmp/demo.mp4" --fps 30 --max-duration 6.6 --size 1280x800 --scale 1
    ffmpeg -v error -i "$tmp/demo.mp4" -vf "fps=15,scale=640:-1:flags=lanczos" "$tmp/%04d.png"
    # Every frame a keyframe: lossy frame diffs skip slow fades, leaving them stuck on screen.
    img2webp -loop 0 -lossy -q 60 -m 6 -kmin 0 -kmax 1 -d 67 "$tmp"/*.png -o "docs/gallery/$name.webp"
done
