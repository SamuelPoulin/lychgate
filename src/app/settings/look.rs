//! The window's look: tinted by the theme on show, light or dark as the system is. In the dark
//! it takes the theme's own night, its background lifted toward its text; in the light, paper
//! with the theme's ink. The theme's accent is its one colour. Labels are sans; theme names,
//! settings and values are monospace, as on the form.
//!
//! Where the desktop blurs what's behind the window, the window is glass: the stage and the
//! header let the desktop show through, and the rail and the bars, which hold most of the text,
//! less so. Text is made to read over the brightest desktop in the light, the darkest in the dark.

use rune::color::{srgb_decode, srgb_encode};
use rune::tok::{TextStyle, motion};
use rune::{Color, Cursor, El, Tx, el, text};

use super::State;
use crate::app::view::Palette;

/// The window's corners, while it floats with a frame of its own, and the preview's on its stage.
pub const RADIUS: f32 = 12.0;
pub const HEADER: f32 = 46.0;
/// How much of the glass is the window's own colour: over the stage and the header, then over
/// the rail and the bars.
const GLASS: [f32; 2] = [0.78, 0.88];

#[derive(Clone, Copy)]
pub struct Look {
    /// The stage and the header.
    pub bg: Color,
    /// The rail and the bars.
    pub side: Color,
    /// Fields, chips and the row on show.
    pub raised: Color,
    pub line: Color,
    pub hover: Color,
    pub text: Color,
    pub text2: Color,
    pub text3: Color,
    /// The theme's accent, made to read on `bg`.
    pub accent: Color,
    pub on_accent: Color,
    pub error: Color,
    /// The window's own edge, where it draws its frame.
    pub edge: Color,
}

fn contrast(a: Color, b: Color) -> f32 {
    let (x, y) = (a.luminance(), b.luminance());
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

/// `a` toward `b` by `t`, as the eye sees the way: in sRGB, not in light. Opaque.
fn mix(a: Color, b: Color, t: f32) -> Color {
    let m = |x: f32, y: f32| srgb_decode(srgb_encode(x) + (srgb_encode(y) - srgb_encode(x)) * t);
    Color {
        r: m(a.r, b.r),
        g: m(a.g, b.g),
        b: m(a.b, b.b),
        a: 1.0,
    }
}

/// `c` moved toward `toward` until it reads on `bg` at `ratio`, or as far as it goes.
fn readable(c: Color, bg: Color, toward: Color, ratio: f32) -> Color {
    let mut c = c.alpha(1.0);
    for _ in 0..16 {
        if contrast(c, bg) >= ratio {
            break;
        }
        c = mix(c, toward, 0.12);
    }
    c
}

impl Look {
    /// The look for a theme with colours `s`: its night, or its paper; glass where the desktop
    /// blurs what's behind the window.
    pub fn new(dark: bool, s: &Palette, glass: bool) -> Look {
        let night = s.background.alpha(1.0);
        let ink = s.text.alpha(1.0);
        let accent = s.accent.alpha(1.0);
        let toward = if dark { Color::WHITE } else { Color::BLACK };
        let (bg, side, raised, ink) = if dark {
            let surface = |k: f32| mix(mix(night, ink, k), accent, 0.05);
            (surface(0.10), surface(0.135), surface(0.2), ink)
        } else {
            let paper = |k: f32| mix(mix(Color::WHITE, ink, k), accent, 0.06);
            (paper(0.18), paper(0.30), paper(0.46), mix(night, ink, 0.12))
        };
        // What text is read on: the stage, or the stage as glass over the desktop least like it,
        // white behind a dark window, black behind a light one.
        let ground = if glass { mix(bg, toward, 1.0 - GLASS[0]) } else { bg };
        let ink = readable(ink, ground, toward, if dark { 9.0 } else { 12.0 });
        let accent = readable(accent, ground, toward, 3.0);
        let on_accent = if contrast(bg, accent) >= contrast(Color::WHITE, accent) {
            bg
        } else {
            Color::WHITE
        };
        let [stage, rail] = if glass { GLASS } else { [1.0, 1.0] };
        Look {
            bg: bg.alpha(stage),
            side: side.alpha(rail),
            raised: raised.alpha(rail),
            line: ink.alpha(if dark { 0.11 } else { 0.12 }),
            hover: ink.alpha(0.06),
            text: ink,
            text2: readable(mix(ground, ink, 0.72), ground, toward, 4.5),
            text3: readable(mix(ground, ink, 0.5), ground, toward, 3.0),
            accent,
            on_accent,
            error: readable(s.error.alpha(1.0), ground, toward, 4.5),
            edge: ink.alpha(if dark { 0.16 } else { 0.22 }),
        }
    }
}

pub fn sans(size: f32) -> TextStyle {
    TextStyle::new(size, 400.0)
}

pub fn strong(size: f32) -> TextStyle {
    TextStyle::new(size, 600.0)
}

pub fn mono(size: f32) -> TextStyle {
    TextStyle::new(size, 400.0).mono()
}

/// A small uppercase heading over a group of rows.
pub fn heading(look: &Look, title: &str) -> El {
    text(title.to_uppercase())
        .font(TextStyle::new(10.5, 600.0).tracking(0.9))
        .color(look.text3)
}

/// Something to press: focusable, with the pointer and the hover tint.
pub fn pressable(look: &Look, e: El, role: &'static str, label: impl Into<String>) -> El {
    e.role(role)
        .label(label)
        .focusable(true)
        .hover(look.hover)
        .cursor(Cursor::Pointer)
}

/// A text button: outlined, or filled with the accent for the one action that matters.
pub fn button(look: &Look, key: &'static str, label: &str, primary: bool, press: fn(&mut State, &mut Tx)) -> El {
    let (fill, color, edge) = if primary {
        (look.accent, look.on_accent, look.accent)
    } else {
        (Color::TRANSPARENT, look.text, look.line)
    };
    let hover = if primary { fill.mix(color, 0.12) } else { look.hover };
    pressable(look, el().key(key), "button", label)
        .h(30.0)
        .px(14.0)
        .center()
        .radius(7.0)
        .fill(fill)
        .border(1.0, edge)
        .hover(hover)
        .on_press_tx(press)
        .child(text(label).font(strong(12.5)).color(color).a11y_hidden())
}

/// One of a row of mutually exclusive choices: the scenes, the sizes.
pub fn chip(look: &Look, key: String, label: &str, on: bool) -> El {
    let color = if on { look.text } else { look.text2 };
    pressable(look, el().key(key), "radio", label)
        .checked(on)
        .h(26.0)
        .px(10.0)
        .center()
        .radius(6.0)
        .fill(if on { look.raised } else { Color::TRANSPARENT })
        .motion(motion::SNAPPY)
        .child(text(label).font(mono(12.0)).color(color).a11y_hidden())
}
