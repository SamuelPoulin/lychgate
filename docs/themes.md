# Themes

A theme is a folder with a `theme.toml`. The [bundled themes](../themes) are the examples to start from.

```sh
lychgate new themes/mine
lychgate check themes/mine
lychgate --theme themes/mine --snap out.png --scene typing   # also: fail, success, locks
```

Layers stack bottom to top, each a `type`:

```toml
version = 1
name = "Mine"

[[layer]]
type = "image"         # a png, jpg or gif
source = "wallpaper.jpg"

[[layer]]
type = "shader"        # your WGSL; `source` is optional, read with src(uv)
file = "steam.wgsl"

[[layer]]
type = "ascii"         # a picture, or without `source` the layers below, as characters
cell = 11
```

`[ui]` sets the form's colors and `[effects]` what plays on a wrong or right password. Every field is in [theme.schema.json](theme.schema.json).

A shader defines `fn shade(uv: vec2<f32>, px: vec2<f32>) -> vec4<f32>` and reads the login state from `lg`: `time`, `typing`, `fail`, `success`, `chars`, the password `field`, the form's `screen`, the theme's colors and more, listed in [prelude.wgsl](../src/shaders/prelude.wgsl) with the helpers `below`, `src`, `lg_noise` and `lg_fbm`.
