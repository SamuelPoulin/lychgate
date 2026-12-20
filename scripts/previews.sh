#!/bin/sh
# Renders every theme's and showcase's demo from docs/demo.json into docs/gallery, as the
# animated WebP the gallery shows, and the settings window's as AVIF. Needs ffmpeg (with SVT-AV1)
# and img2webp (libwebp's tools).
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
# The settings window at 2x, as AVIF: WebP can't hold its detail at a sane size. It shows this
# machine's themes and visits ducks, one of yours:
# sudo cp -r docs/showcase/gif-ascii /etc/lychgate/themes/ducks
rm -f "$tmp"/*
target/release/lychgate settings --scene typing --script docs/settings-demo.json --out "$tmp" --fps 30 --max-duration 15.5 --scale 2
ffmpeg -v error -y -framerate 30 -i "$tmp/frame_%04d.png" -vf "scale=1180:-1:flags=lanczos" \
    -c:v libsvtav1 -crf 24 -preset 4 -pix_fmt yuv420p -g 300 -svtav1-params tune=0 docs/gallery/settings.avif
