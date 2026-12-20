# Themes

![lychgate settings](gallery/settings.avif)

```toml
# /etc/lychgate/config.toml
theme = "candlewake"
```

Your own go in `/etc/lychgate/themes`. `lychgate new <dir>` starts one. One from the internet is a folder too:

```sh
sudo git clone <url> /etc/lychgate/themes/<name>
lychgate check <name>
```

`check` catches mistakes, not a shader too heavy for your GPU, which can stall the login screen: install themes you trust.

Or in a window: **Lychgate** in your desktop's apps (on KDE, also System Settings › Colors & Themes), or `lychgate settings`. It previews each theme live, makes one from a picture or GIF of yours, and tunes the settings below. Apply asks for an administrator's password, then has the login screen's user load the change before putting it in place; `lychgate rollback` undoes the last one, and again redoes it.

Some themes have settings: the `override` constants in their shaders. Set them by theme:

```toml
# /etc/lychgate/config.toml
[params.hagstone]
ROLL = 0.4 # radians the picture turns
TILT = 0.5 # radians above the disk
```

## Candlewake

![Candlewake](gallery/candlewake.webp)

## Rushlight

![Rushlight](gallery/rushlight.webp)

## Hagstone

![Hagstone](gallery/hagstone.webp)

## Plain

![Plain](gallery/plain.webp)

## Pictures and GIFs

<table>
<tr>
<td width="50%"><b>Picture + shader</b><br><img src="gallery/picture.webp" alt="Picture with shader"></td>
<td width="50%"><b>GIF</b><br><img src="gallery/gif.webp" alt="GIF"></td>
</tr>
<tr>
<td width="50%"><b>Picture as ASCII</b><br><img src="gallery/picture-ascii.webp" alt="Picture as ASCII"></td>
<td width="50%"><b>GIF as ASCII</b><br><img src="gallery/gif-ascii.webp" alt="GIF as ASCII"></td>
</tr>
</table>

<sub>Stills from Studio Ghibli's <i>Spirited Away</i>, for illustration only.</sub>
