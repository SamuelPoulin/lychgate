#!/bin/sh
# Renders every theme's and showcase's demo from docs/demo.json into docs/gallery, as the
# animated WebP the gallery shows. Needs ffmpeg.
set -eu

cargo build --release
mkdir -p docs/gallery
for dir in themes/*/ docs/showcase/*/; do
    name=$(basename "$dir")
    video=$(mktemp --suffix .mp4)
    target/release/lychgate --theme "$dir" --script docs/demo.json --video "$video" --fps 30 --max-duration 6.6 --size 1280x800 --scale 1
    ffmpeg -v error -y -i "$video" -vf "fps=15,scale=640:-1:flags=lanczos" -c:v libwebp_anim -quality 60 -compression_level 6 -loop 0 -an "docs/gallery/$name.webp"
    rm "$video"
done
