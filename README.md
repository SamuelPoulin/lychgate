# Lychgate

A Wayland login screen for [greetd](https://sr.ht/~kennylevinsen/greetd/) and [cage](https://github.com/cage-kiosk/cage), themed with shaders, images, GIFs, and live ASCII. In the spirit of [ly](https://codeberg.org/fairyglade/ly), drawn with [Rune](https://github.com/anomalyco/rune).

![Candlewake](docs/gallery/candlewake.webp)

```sh
cargo run                         # try it locally (dev password: lychgate)
scripts/install.sh
sudo systemctl enable greetd      # disable your current display manager first
```

Switch themes with `theme = "candlewake"` in `/etc/lychgate/config.toml`. Put your own in `/etc/lychgate/themes` (`lychgate new <dir>` to start one, `lychgate check <dir>` to test it).

## Themes

<table>
<tr>
<td width="50%"><b>Rushlight</b><br><img src="docs/gallery/rushlight.webp" alt="Rushlight"></td>
<td width="50%"><b>Plain</b><br><img src="docs/gallery/plain.webp" alt="Plain"></td>
</tr>
</table>

## Your own picture or GIF

As it is, under a shader, or as ASCII ([examples](docs/showcase)).

<table>
<tr>
<td width="50%"><b>Picture + shader</b><br><img src="docs/gallery/picture.webp" alt="Picture with shader"></td>
<td width="50%"><b>GIF</b><br><img src="docs/gallery/gif.webp" alt="GIF"></td>
</tr>
<tr>
<td width="50%"><b>Picture as ASCII</b><br><img src="docs/gallery/picture-ascii.webp" alt="Picture as ASCII"></td>
<td width="50%"><b>GIF as ASCII</b><br><img src="docs/gallery/gif-ascii.webp" alt="GIF as ASCII"></td>
</tr>
</table>

<sub>Stills from Studio Ghibli's <i>Spirited Away</i>, for illustration only.</sub>
