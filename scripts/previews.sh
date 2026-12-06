#!/bin/sh
# Renders every theme's and showcase's still and demo video into docs/gallery, from docs/demo.json.
# With ffmpeg installed, videos are re-encoded about three times smaller.
set -eu

cargo build --release
mkdir -p docs/gallery
for dir in themes/*/ docs/showcase/*/; do
    name=$(basename "$dir")
    bin=target/release/lychgate
    $bin --theme "$dir" --snap "docs/gallery/$name.png" --scene typing --at 0.2 --size 1280x800 --scale 1
    video="docs/gallery/$name.mp4"
    $bin --theme "$dir" --script docs/demo.json --video "$video" --fps 30 --max-duration 6.6 --size 1280x800 --scale 1
    if command -v ffmpeg >/dev/null; then
        ffmpeg -v error -y -i "$video" -c:v libx264 -crf 26 -preset slow -pix_fmt yuv420p -movflags +faststart -an "$video.tmp.mp4"
        mv "$video.tmp.mp4" "$video"
    fi
done
