# Lychgate

A small gate before your desktop.

Greeter for [greetd](https://sr.ht/~kennylevinsen/greetd/). Themes are shaders, pictures, GIFs, or ASCII.

![Candlewake](docs/gallery/candlewake.webp)

```sh
cargo run                       # password: lychgate
scripts/install.sh
sudo systemctl enable greetd
```

```toml
# /etc/lychgate/config.toml
theme = "candlewake"
```

Your own go in `/etc/lychgate/themes`. `lychgate new <dir>` starts one.

## Themes

<table>
<tr>
<td width="50%"><b>Rushlight</b><br><img src="docs/gallery/rushlight.webp" alt="Rushlight"></td>
<td width="50%"><b>Plain</b><br><img src="docs/gallery/plain.webp" alt="Plain"></td>
</tr>
</table>

## Pictures and GIFs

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

<sub>Stills from Studio Ghibli's <i>Spirited Away</i>, for illustration only. Setups in <a href="docs/showcase">docs/showcase</a>.</sub>
