#!/usr/bin/env python3
"""Draws the README banner, two portfolio slides and the app icon from Candlewake's shaders, as vector ASCII.

    python3 scripts/brand.py    # writes docs/brand/*.svg and data/<app id>.svg; needs numpy and fontTools
"""

import glob
import math
from pathlib import Path

import numpy as np
from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.pens.transformPen import TransformPen
from fontTools.ttLib import TTFont

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "docs" / "brand"
ICON = ROOT / "data" / "io.github.samuelpoulin.Lychgate.svg"

BG = "#050304"
BONE = "#e6d8bf"
GOLD = "#d6ad62"

CHARSET = " .,:;i1tfLCG08@"
TAGLINE = "a small gate before your desktop"
RUNES = "ᛚᛁᚳ᛫ᚷᛠᛏ"  # Old English līc-geat


def num(v):
    return f"{v:.2f}".rstrip("0").rstrip(".")


class Font:
    def __init__(self, path):
        f = TTFont(path)
        self.glyphs = f.getGlyphSet()
        self.cmap = f.getBestCmap()
        self.upm = f["head"].unitsPerEm
        self.hmtx = f["hmtx"]

    def glyph(self, ch, size, x=0.0, y=0.0):
        name = self.cmap[ord(ch)]
        s = size / self.upm
        pen = SVGPathPen(self.glyphs, ntos=num)
        self.glyphs[name].draw(TransformPen(pen, (s, 0, 0, -s, x, y)))
        return pen.getCommands(), self.hmtx[name][0] * s

    def path(self, text, size, x, y, color, anchor="start", track=0.0):
        w = sum(self.glyph(c, size)[1] for c in text) + track * (len(text) - 1)
        if anchor == "middle":
            x -= w / 2
        out = []
        for c in text:
            d, adv = self.glyph(c, size, x, y)
            out.append(d)
            x += adv + track
        return f'<path d="{"".join(out)}" fill="{color}"/>'


MONO = Font("/usr/share/fonts/TTF/DejaVuSansMono.ttf")
MONO_BOLD = Font("/usr/share/fonts/TTF/DejaVuSansMono-Bold.ttf")
PLEX = Font(glob.glob(str(Path.home() / ".cargo/git/checkouts/rune-*/*/themes/opencode/assets/fonts/IBMPlexMono-Medium.ttf"))[0])
RUNIC = Font("/usr/share/fonts/noto/NotoSansRunic-Regular.ttf")


def svg(w, h, body, defs, scale=1):
    return f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {h}" width="{num(w * scale)}" height="{num(h * scale)}"><defs>{defs}</defs>{body}</svg>\n'


# src/shaders/prelude.wgsl


def hash_cell(ix, iy):
    m = np.uint64(0xFFFFFFFF)
    x, y = (ix & 0xFFFFFFFF).astype(np.uint64), (iy & 0xFFFFFFFF).astype(np.uint64)
    h = (x * np.uint64(747796405) + y * np.uint64(2891336453) + np.uint64(1)) & m
    h = (((h >> ((h >> np.uint64(28)) + np.uint64(4))) ^ h) * np.uint64(277803737)) & m
    return (((h >> np.uint64(22)) ^ h) & m).astype(np.float64) / 4294967295.0


def noise(x, y):
    ix, iy = np.floor(x), np.floor(y)
    fx, fy = x - ix, y - iy
    ux, uy = fx * fx * (3 - 2 * fx), fy * fy * (3 - 2 * fy)
    ix, iy = ix.astype(np.int64), iy.astype(np.int64)
    a, b = hash_cell(ix, iy), hash_cell(ix + 1, iy)
    c, d = hash_cell(ix, iy + 1), hash_cell(ix + 1, iy + 1)
    return (a + (b - a) * ux) * (1 - uy) + (c + (d - c) * ux) * uy


def fbm(x, y):
    v, a = 0.0, 0.5
    for _ in range(5):
        v = v + a * noise(x, y)
        x, y = x * 2.03 + 17, y * 2.03 + 9
        a *= 0.5
    return v / 0.97


def smoothstep(e0, e1, x):
    t = np.clip((x - e0) / (e1 - e0), 0, 1)
    return t * t * (3 - 2 * t)


# themes/candlewake


def smoke(u, v, aspect, t):
    px, py = (u - 0.5) * aspect, v
    wx = fbm(px * 3, py * 3 + t * 0.15)
    wy = fbm(px * 3 + 5.2, py * 3 + t * 0.12)
    n = fbm(px * 2.5 + wx * 1.8, py * 2.5 + wy * 1.8 + t * 0.25)
    flicker = 0.85 + 0.15 * noise(np.array(t * 7.0), np.array(0.0))
    glow = np.exp(-np.hypot(px, (1 - v) * 1.2) * 1.6) * flicker
    s = smoothstep(0.3, 0.85, n) * (0.5 + glow)
    c = np.stack([s * 1.2 + glow * 0.4, 0.55 * s * 1.2 + 0.6 * glow * 0.4, 0.2 * s * 1.2 + 0.25 * glow * 0.4])
    return c * (0.2 + 0.8 * smoothstep(0.2, 0.6, np.hypot((u - 0.5) * aspect, v - 0.5)))


def ward(px, py, r, w, chars, t, gain):
    def line(d):
        return smoothstep(w, 0.0, np.abs(d))

    rad = np.hypot(px, py)
    inside = (rad <= r + w).astype(float)
    light = line(rad - r) + 0.6 * line(rad - r * 1.1)
    for k in range(6):
        a = k * math.pi / 3 + math.pi / 6
        woken = 1.0 if chars > k else 0.3
        light = light + line(np.hypot(px - r * math.cos(a), py - r * math.sin(a)) - r) * inside * woken
    i = light * (0.75 + 0.25 * math.sin(t * 1.3)) * gain
    return np.array([1.0, 0.62, 0.25]).reshape(3, 1, 1) * np.minimum(i, 1.5), np.clip(i, 0, 1)


def over(below, color, alpha):
    return below * (1 - alpha) + color * alpha


def grid(cols, rows):
    return np.meshgrid((np.arange(cols) + 0.5) / cols, (np.arange(rows) + 0.5) / rows)


def candlewake(cols, rows, aspect, t, chars, ward_r, smoke_k, ward_cx=0.5):
    u, v = grid(cols, rows)
    m = min(aspect, 1.0)
    w = max(0.016, 0.75 / (cols if aspect < 1 else rows))
    col, a = ward((u - ward_cx) * aspect / m, (v - 0.5) / m, ward_r, w, chars, t, 2.2)
    return np.clip(over(smoke(u, v, aspect, t) * smoke_k, col, a), 0, 1)


def candle(cols, rows, aspect, t):
    """A candle at the foot, its smoke climbing into the ward."""
    u, v = grid(cols, rows)
    x = (u - 0.5) * aspect
    fy = 0.73
    body = ((np.abs(x) < 0.055) & (v > 0.775) & (v < 0.98)).astype(float)
    body *= 0.25 + 0.6 * np.exp(-(v - 0.775) * 6) * (1 - np.abs(x) / 0.07)
    dx, dy = x / 0.028, (v - fy) / np.where(v < fy, 0.075, 0.035)
    flame = np.exp(-(dx * dx + dy * dy) * 1.4)
    halo = np.exp(-np.hypot(x, (v - fy) * 0.8) * 13)
    wob = 0.05 * (fbm(v * 3 + t * 0.2, np.full_like(v, 2.0)) - 0.5) * (fy - v) * 6
    spread = 0.01 + 0.22 * np.clip(fy - v, 0, 1) ** 1.5
    plume = np.exp(-np.abs(x - wob) / spread) * (v < fy) * smoothstep(0.0, 0.15, fy - v)
    plume *= smoothstep(0.35, 0.8, fbm(x * 7 + 3, v * 5 + t * 0.4)) * 1.6
    plume *= 1 - 0.85 * smoothstep(0.24, 0.2, np.hypot(x, v - 0.3))
    col, a = ward(x, v - 0.3, 0.22, 0.014, 6, 1.2, 1.0)
    rgb = (
        np.array([1.0, 0.85, 0.6]).reshape(3, 1, 1) * flame * 1.4
        + np.array([1.0, 0.6, 0.25]).reshape(3, 1, 1) * halo * 0.8
        + np.array([0.9, 0.62, 0.35]).reshape(3, 1, 1) * plume * 0.6
        + np.array([0.95, 0.85, 0.7]).reshape(3, 1, 1) * body
    )
    return np.clip(over(rgb, col, a), 0, 1)


def vignette(rgb, ragged, inner=0.7, outer=1.0):
    _, rows, cols = rgb.shape
    u, v = grid(cols, rows)
    d = np.hypot((u - 0.5) / 0.5, (v - 0.5) / 0.5) + ragged * (fbm(u * 6 + 11, v * 6 + 3) - 0.5)
    return rgb * smoothstep(outer, inner, d)


# ASCII, as src/shaders/ascii.wgsl draws it


def cells(rgb, min_l):
    """rgb: (3, rows, cols) in 0..1. Yields (row, col, character index, fill) for each cell drawn.
    Cells keep their hue, like the theme."""
    n = len(CHARSET)
    l = np.clip(rgb[0] * 0.299 + rgb[1] * 0.587 + rgb[2] * 0.114, 0, 1)
    idx = np.minimum((l * n).astype(int), n - 1)
    tint = rgb / np.maximum(rgb.max(axis=0), 1e-4) * (0.55 + 0.45 * np.sqrt(l))
    rows, cols = l.shape
    for r in range(rows):
        for c in range(cols):
            if idx[r, c] == 0 or l[r, c] < min_l:
                continue
            yield r, c, idx[r, c], "#%02x%02x%02x" % tuple(int(v * 255) for v in np.round(np.clip(tint[:, r, c], 0, 1) * 12) / 12)


def ascii_art(rgb, y0, cw, ch, min_l):
    """Returns (defs, body): one glyph path per character, reused."""
    size = cw / MONO.glyph("0", 1)[1]
    defs = []
    for i, c in enumerate(CHARSET[1:], 1):
        d, adv = MONO.glyph(c, size)
        defs.append(f'<path id="g{i}" d="{d}" transform="translate({num((cw - adv) / 2)} {num(ch * 0.76)})"/>')
    groups = {}
    for r, c, i, fill in cells(rgb, min_l):
        groups.setdefault(fill, []).append(f'<use href="#g{i}" x="{num(c * cw)}" y="{num(y0 + r * ch)}"/>')
    return "".join(defs), "".join(f'<g fill="{f}">{"".join(u)}</g>' for f, u in groups.items())


def ascii_paths(rgb, x0, y0, cw, ch, font):
    """As ascii_art, with each character's outline written out in place: one path per colour."""
    size = cw / font.glyph("0", 1)[1]
    pad = [(cw - font.glyph(c, size)[1]) / 2 for c in CHARSET]
    groups = {}
    for r, c, i, fill in cells(rgb, 0.0):
        groups.setdefault(fill, []).append(font.glyph(CHARSET[i], size, x0 + c * cw + pad[i], y0 + r * ch + ch * 0.76)[0])
    return "".join(f'<path d="{"".join(d)}" fill="{f}"/>' for f, d in groups.items())


# Pieces


def banner():
    cols, rows, cw, ch = 110, 26, 8, 14
    W, H = cols * cw, rows * ch
    rgb = candlewake(cols, rows, W / H, t=4.0, chars=4, ward_r=0.4, smoke_k=0.9, ward_cx=0.24)
    defs, art = ascii_art(rgb, 0, cw, ch, 0.0)
    defs += f'<clipPath id="r"><rect width="{W}" height="{H}" rx="14"/></clipPath>'
    defs += f'<linearGradient id="fade"><stop offset="0.38" stop-color="{BG}" stop-opacity="0"/><stop offset="0.55" stop-color="{BG}" stop-opacity="0.8"/></linearGradient>'
    title = PLEX.path("lychgate", 64, W * 0.5, H / 2 + 14, BONE) + MONO.path(TAGLINE, 17, W * 0.5 + 4, H / 2 + 52, "#e6d8bfa0")
    body = f'<g clip-path="url(#r)"><rect width="{W}" height="{H}" fill="{BG}"/>{art}<rect width="{W}" height="{H}" fill="url(#fade)"/>{title}</g>'
    return svg(W, H, body, defs)


# Slides fill the 300px-wide project cards on samuelpoulin.ca at 300x500, drawn at 2x. They bring
# their own background, since the site shows the same image in light and dark mode.
W, H = 600, 1000
PAGE = f'<rect width="{W}" height="{H}" fill="{BG}"/>'


def slide_candle():
    top, cols, rows = 840, 84, 66
    defs, art = ascii_art(candle(cols, rows, W / top, t=2.0), 0, W / cols, top / rows, 0.1)
    name = PLEX.path("lychgate", 72, W / 2, 918, BONE, "middle", 2.88) + RUNIC.path(RUNES, 22, W / 2, 968, GOLD, "middle", 6.6)
    return svg(W, H, PAGE + art + name, defs, 0.5)


def slide_scene():
    art_h, cols, rows = 800, 84, 64
    rgb = vignette(candlewake(cols, rows, W / art_h, t=4.0, chars=6, ward_r=0.33, smoke_k=1.0), ragged=0.3)
    defs, art = ascii_art(rgb, 20, W / cols, art_h / rows, 0.04)
    name = PLEX.path("lychgate", 72, W / 2, 900, BONE, "middle", 2.88) + MONO.path(TAGLINE, 17, W / 2, 945, "#e6d8bfa0", "middle")
    return svg(W, H, PAGE + art + name, defs, 0.5)


def icon():
    """The app icon: the scene slide's ward and smoke, on a dark tile whose edges land on whole pixels at
    every multiple of 16px, its corners nearer GNOME's and Breeze's tiles than a phone's. Bold, to hold
    at 48px. Each character's outline is written out, as <use> is beyond simpler icon renderers such
    as nanosvg."""
    S, tile, rx, cols, rows = 128, 112, 16, 32, 19
    m, cw, ch = (S - tile) / 2, tile / cols, tile / rows
    u, v = grid(cols, rows)
    # At gain 1.3 the lines are gold 0s and amber Gs, with 8s where they cross, as on the slide; a
    # little heavier than the slide's lines, to read at 32px.
    col, a = ward(u - 0.5, v - 0.5, 0.37, 0.044, 6, 1.2, 1.3)
    # The smoke fades out just past the ward's outer ring (1.1r + w), a cell short of the tile's edge.
    rgb = vignette(np.clip(over(smoke(u, v, 1.0, 4.0) * 0.45, col, a), 0, 1), ragged=0.2, inner=0.88, outer=0.96)
    glow = "".join(f'<stop offset="{o}" stop-color="#5a2c0a" stop-opacity="{op}"/>' for o, op in [(0, 0.5), (1, 0)])
    defs = f'<radialGradient id="glow" cx="0.5" cy="0.5" r="0.5">{glow}</radialGradient>'
    rect = f'<rect x="{num(m)}" y="{num(m)}" width="{tile}" height="{tile}" rx="{rx}"'
    rim = f'<rect x="{num(m + 0.5)}" y="{num(m + 0.5)}" width="{tile - 1}" height="{tile - 1}" rx="{num(rx - 0.5)}" fill="none" stroke="#ffffff" stroke-opacity="0.09"/>'
    body = f'{rect} fill="{BG}"/>{rect} fill="url(#glow)"/>{rim}' + ascii_paths(rgb, m, m, cw, ch, MONO_BOLD)
    return svg(S, S, body, defs)


if __name__ == "__main__":
    OUT.mkdir(parents=True, exist_ok=True)
    for name, make in [("banner", banner), ("slide-candle", slide_candle), ("slide-scene", slide_scene)]:
        (OUT / f"{name}.svg").write_text(make())
    ICON.write_text(icon())
    print(f"wrote {OUT} and {ICON}")
