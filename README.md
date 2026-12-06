# Lychgate

A GPU-rendered Wayland login screen for [greetd](https://sr.ht/~kennylevinsen/greetd/), themed with shaders, media, and live ASCII. In the spirit of [ly](https://codeberg.org/fairyglade/ly), built with [Rune](https://github.com/anomalyco/rune).

![Candlewake](docs/gallery/candlewake.webp)

## Try & Install

Requires `greetd` and [cage](https://github.com/cage-kiosk/cage).

```sh
cargo run                         # preview locally (dev password: lychgate)
scripts/install.sh
sudo systemctl enable greetd      # after disabling your current display manager
```

Select a theme in `/etc/lychgate/config.toml`:

```toml
theme = "candlewake"
```

## Themes

<table>
<tr>
<td width="50%"><b>Rushlight</b><br><img src="docs/gallery/rushlight.webp" alt="Rushlight"></td>
<td width="50%"><b>Plain</b><br><img src="docs/gallery/plain.webp" alt="Plain"></td>
</tr>
</table>

Or bring your own image, GIF, ASCII layer, or WGSL shader — examples in [docs/showcase](docs/showcase).

<table>
<tr>
<td width="50%"><b>Image + shader</b><br><img src="docs/gallery/picture.webp" alt="Image with shader"></td>
<td width="50%"><b>GIF</b><br><img src="docs/gallery/gif.webp" alt="GIF"></td>
</tr>
<tr>
<td width="50%"><b>Image as ASCII</b><br><img src="docs/gallery/picture-ascii.webp" alt="Image as ASCII"></td>
<td width="50%"><b>GIF as ASCII</b><br><img src="docs/gallery/gif-ascii.webp" alt="GIF as ASCII"></td>
</tr>
</table>

## Customize

A theme is a folder in `/etc/lychgate/themes` with a `theme.toml`. Scaffold one with `lychgate new <dir>`, validate with `lychgate check <dir>`, or point your coding agent at the repo.

<sub>Showcase media from Studio Ghibli's <i>Spirited Away</i>, for illustration only.</sub>
