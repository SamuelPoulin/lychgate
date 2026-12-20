//! The window: the preview on a stage, and beside it a rail of themes and the chosen one's
//! picture and settings, or the builder while a theme is being made. A bar along the bottom
//! says whether the login screen is set up, and what Apply would change.

use rune::tok::motion;
use rune::{
    Color, Cursor, Cx, DecorationMode, Drag, El, Key, KeyEvent, Phase, Pixels, ScrollSpec, SurfaceFit, SystemMaterial,
    Tx, WindowBackdrop, col, effect, el, row, text, text_input,
};

use super::builder::{self, Builder, STYLES};
use super::look::{self, Look, button, chip, heading, mono, pressable, sans, strong};
use super::{BAR, Entry, FIELD, Origin, PICTURES, PREVIEW, RAIL, SCENES, SCREEN, Staged, State};
use crate::config::Config;
use crate::layers::Override;
use crate::login::Phase as LoginPhase;

/// Room around the preview on the stage.
const PAD: f32 = 28.0;
/// The row of scenes under the preview, with its gap.
const CONTROLS: f32 = 30.0 + 14.0;

fn fill(e: El) -> El {
    e.pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
}

/// A border over rounded corners, taking no input: the edge of something rounded.
fn edge(key: &'static str, radius: f32, color: Color) -> El {
    fill(el().key(key).radius(radius).border(1.0, color))
        .inert()
        .a11y_hidden()
}

/// A line over another, as wide as there's room for: a name over what it is.
fn stack(top: El, bottom: El) -> El {
    col().gap(3.0).grow(1.0).min_w(0.0).child(top).child(bottom)
}

fn quiet(look: &Look, words: impl Into<String>) -> El {
    text(words.into()).font(sans(11.5)).color(look.text3)
}

/// A group under a heading, its rows `gap` apart and at least 8 below the heading.
fn section(look: &Look, key: &'static str, title: &str, gap: f32) -> El {
    col()
        .key(key)
        .gap(gap)
        .child(heading(look, title).ml(6.0).mb((8.0 - gap).max(0.0)))
}

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    // Glass only where the desktop blurs what's behind it: over a sharp one, text wouldn't read.
    let glass = s.glass || cx.window_backdrop_supported(WindowBackdrop::Blur);
    let look = Look::new(cx.system_dark(), &s.colors, glass);
    cx.focus_ring(2.0, 2.0, look.accent);
    // Rounded where the window draws its own frame, as on GNOME, while it floats.
    let own_frame = s.glass || cx.decoration_mode() == DecorationMode::Client;
    let tiled = cx.tiled_edges().is_some_and(|e| e.any());
    let floats = !cx.is_maximized() && !cx.is_full_screen() && !tiled;
    let radius = if own_frame && floats { look::RADIUS } else { 0.0 };
    // The top bar drags the window. Rune draws the desktop's window buttons over its end on
    // GNOME; KDE and tiling desktops draw their own frame above it.
    let header = row()
        .key("header")
        .h(look::HEADER)
        .w_full()
        .center()
        .window_drag()
        .fill(look.bg)
        .border_sides([0.0, 0.0, 1.0, 0.0], look.line)
        .child(text("Lychgate").font(strong(13.0)).color(look.text));
    let mut window = col().key("window").w_full().h_full();
    // The stage and the bars tint the glass; under them, the desktop's blur, cut to the corners.
    window = match (glass, rune::is_headless()) {
        (true, false) => window.system_material(SystemMaterial::Sidebar),
        // A screenshot has no desktop to blur, and the material would draw a tint of its own: the
        // window is left clear, as it is over the blur.
        (true, true) => window,
        (false, _) => window.fill(look.bg),
    };
    if radius > 0.0 {
        window = window.radius(radius).clip_rounded(radius);
    }
    window
        .on_window_focus(|s: &mut State, focused, _| s.focused = focused)
        .on_key(|s: &mut State, k: &KeyEvent, _| {
            let leave = k.key == Key::Escape && s.builder.is_some();
            if leave {
                s.close_builder();
            }
            leave
        })
        // A picture dropped anywhere starts a theme with it.
        .on_drop_files(|s: &mut State, files, _| s.dropped(files))
        .accepts_extensions(&PICTURES)
        .on_drop_hover(|s: &mut State, over, _| s.dropping = over)
        .child(header)
        .child(
            row()
                .key("middle")
                .grow(1.0)
                .min_h(0.0)
                .child(stage(s, &look))
                .child(rail(s, &look)),
        )
        .child(bottom_bar(s, &look))
        .children(s.deleting.as_deref().and_then(|id| deleting(s, &look, id)))
        // The window's edge, over everything: without a shadow, it's what outlines the window.
        .children((radius > 0.0).then(|| edge("window-edge", radius, look.edge)))
}

// ─── The stage ──────────────────────────────────────────────────────────────────────────────

/// The preview's size: the screen's proportions, as large as the stage holds.
fn preview_size(s: &State) -> (f32, f32) {
    let [w, h] = s.stage;
    let w = (w - 2.0 * PAD).min((h - 2.0 * PAD - CONTROLS) * SCREEN[0] / SCREEN[1]);
    let w = w.max(240.0).floor();
    (w, (w * SCREEN[1] / SCREEN[0]).round())
}

fn stage(s: &State, look: &Look) -> El {
    let (w, h) = preview_size(s);
    let asking = s.builder.as_ref().is_some_and(|b| b.picture.is_none());
    let stage = col()
        .key("stage")
        .grow(1.0)
        .min_w(0.0)
        .h_full()
        .min_h(0.0)
        .center()
        .gap(14.0)
        .fill(look.bg)
        .on_layout(|s: &mut State, [_, _, w, h]| s.stage = [w, h]);
    if asking {
        return stage.child(drop_zone(s, look, w, h + CONTROLS));
    }
    let scenes = SCENES.iter().map(|&(scene, label)| {
        chip(look, format!("scene-{label}"), label, s.scene == scene).on_press(move |s: &mut State| s.play(scene))
    });
    let controls = row()
        .key("stage-controls")
        .w(w)
        .center_y()
        .justify_between()
        // Replays what the login screen does: idle, typing, a wrong password, the right one.
        .child(row().key("scenes").gap(2.0).children(scenes))
        .child(button(look, "try", "Try it", false, |s, _| s.try_full_screen()));
    stage
        .child(preview(s, look, w, h))
        .child(controls)
        .children(s.dropping.then(|| fill(drop_veil(look))))
}

/// The login screen as it will look: the theme drawn live by the login screen's own renderer,
/// with the form over it at its true proportions.
fn preview(s: &State, look: &Look, w: f32, h: f32) -> El {
    el().key("preview")
        .size(w, h)
        // Rounded as the window is: the backdrop's blit cuts the corners (`blit.wgsl`).
        .child(fill(effect(PREVIEW).key("preview-theme").radius(look::RADIUS)))
        .child(fill(form(
            s,
            w / SCREEN[0] * s.draft.over_auto(s.display.0, s.display.1),
        )))
        .child(edge("preview-edge", look::RADIUS, look.line))
}

/// The login form, `k` times its size: the clock, the host, the panel and the footer.
fn form(s: &State, k: f32) -> El {
    let c = &s.colors;
    let t = |words: &str, pt: f32, color: Color| text(words).font(mono(pt * k)).color(color);
    let line = |label: &str, value: El| {
        row()
            .center_y()
            .child(t(label, 14.0, c.muted).w(96.0 * k))
            .child(value.grow(1.0))
    };
    let caret = el().size(14.0 * 0.6 * k, 14.0 * 1.2 * k).fill(c.accent);
    let password = row()
        .key(FIELD)
        .center_y()
        .child(t(&"•".repeat(s.chars), 14.0, c.text))
        .child(caret);
    let session = row()
        .gap(8.0 * k)
        .child(t("<", 14.0, c.muted))
        .child(t(&s.session, 14.0, c.text))
        .child(t(">", 14.0, c.muted));
    let panel = col()
        .w(400.0 * k)
        .px(20.0 * k)
        .py(16.0 * k)
        .gap(10.0 * k)
        .fill(c.panel)
        .border(1.0, c.muted)
        .child(line("session", session))
        .child(line("login", t(&s.user, 14.0, c.text)))
        .child(line("password", password));
    let welcome = matches!(s.screen.phase, LoginPhase::Welcome { .. });
    let shown = if welcome { 0.0 } else { 1.0 };
    let footer = row()
        .gap(16.0 * k)
        .px(10.0 * k)
        .py(6.0 * k)
        .fill(c.panel)
        .opacity(shown)
        .pin(Some(12.0 * k), None, None, Some(12.0 * k))
        .child(t("F1 shutdown", 11.0, c.muted))
        .child(t("F2 reboot", 11.0, c.muted));
    let clock = col()
        .center()
        .gap(6.0 * k)
        .child(t(&s.clock, 44.0, c.text))
        .child(t(&s.date, 13.0, c.muted));
    let login = col()
        .gap(6.0 * k)
        .live_offset(&s.shake)
        .child(t(&s.host, 12.0, c.accent))
        .child(panel);
    let middle = col()
        .center()
        .gap(28.0 * k)
        .opacity(shown)
        .motion(motion::SNAPPY)
        .child(clock)
        .child(login);
    el().center().child(middle).child(footer)
}

/// Where the builder asks for a picture, before it has one.
fn drop_zone(s: &State, look: &Look, w: f32, h: f32) -> El {
    let over = s.dropping;
    col()
        .key("drop-zone")
        .size(w, h)
        .center()
        .gap(8.0)
        .radius(look::RADIUS)
        .fill(if over { look.accent.alpha(0.1) } else { look.side })
        .border(1.0, if over { look.accent } else { look.line })
        .motion(motion::SNAPPY)
        .child(text("Drop a picture or GIF here").font(strong(16.0)).color(look.text))
        .child(
            text("it becomes the login screen, with the form over it")
                .font(sans(12.5))
                .color(look.text3),
        )
        .child(
            row()
                .mt(14.0)
                .child(button(look, "choose", "Choose…", true, State::choose_picture)),
        )
        .child(quiet(look, "png, jpg or gif").mt(6.0))
}

/// Over the preview while a picture is dragged over the window.
fn drop_veil(look: &Look) -> El {
    col()
        .key("drop-veil")
        .center()
        .gap(6.0)
        .fill(look.bg.alpha(0.86))
        .border(1.0, look.accent)
        .child(text("Drop to make a theme of it").font(strong(15.0)).color(look.text))
        .child(text("a png, jpg or gif").font(sans(12.5)).color(look.text3))
}

// ─── The rail ───────────────────────────────────────────────────────────────────────────────

fn rail(s: &State, look: &Look) -> El {
    let (key, body) = match &s.builder {
        Some(b) => ("rail-builder", making(s, look, b)),
        None => ("rail", choosing(s, look)),
    };
    col()
        .key(key)
        .w(RAIL)
        .h_full()
        .min_h(0.0)
        .fill(look.side)
        .border_sides([0.0, 0.0, 0.0, 1.0], look.line)
        .scroll(ScrollSpec::default())
        .px(12.0)
        .pt(16.0)
        .pb(24.0)
        .gap(26.0)
        .children(body)
}

/// The themes, then the chosen one's picture and settings, then the form's size.
fn choosing(s: &State, look: &Look) -> Vec<El> {
    let e = s.entry();
    let themes = |origin: Origin| {
        let mine = s.themes.iter().enumerate().filter(move |(_, e)| e.origin == origin);
        mine.map(|(i, e)| theme_row(s, look, i, e)).collect::<Vec<_>>()
    };
    let bundled = themes(Origin::Bundled);
    let settings = format!("{} settings", e.id);
    let params = e.params.iter().map(|o| param(s, look, o));
    [
        (!bundled.is_empty()).then(|| section(look, "bundled", "bundled", 2.0).children(bundled)),
        Some(
            section(look, "yours", "yours", 2.0)
                .children(themes(Origin::Yours))
                .child(new_row(look)),
        ),
        picture_section(look, e),
        (!e.params.is_empty()).then(|| section(look, "settings", &settings, 2.0).children(params)),
        Some(section(look, "screen", "screen", 8.0).child(size_row(s, look).px(6.0))),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// A still, filled with `bg` until it's drawn.
fn still(look: &Look, pixels: &Pixels, bg: Color, on: bool, w: f32, h: f32) -> El {
    el().size(w, h)
        .radius(5.0)
        .fill(bg.alpha(1.0))
        .pixels_fit(pixels, SurfaceFit::Fill)
        .border(if on { 1.5 } else { 1.0 }, if on { look.accent } else { look.line })
}

/// A row of the rail's lists, pressed to choose it: a still, then a name over a line about it.
fn list_row(look: &Look, key: String, role: &'static str, label: &str, still: El, name: El, about: &str) -> El {
    pressable(look, row().key(key), role, label)
        .padding(6.0)
        .gap(12.0)
        .center_y()
        .radius(9.0)
        .child(still)
        .child(stack(name, quiet(look, about).truncate()))
}

/// A theme: a still of its login screen, its name, what it is here, and a line on what it is.
fn theme_row(s: &State, look: &Look, i: usize, e: &Entry) -> El {
    let on = i == s.selected;
    let tag = match (&e.error, e.staged) {
        (Some(_), _) => Some(("can't load", look.error)),
        (_, Some(Staged::New)) => Some(("new", look.accent)),
        (_, Some(Staged::Changed)) => Some(("changed", look.accent)),
        _ if e.id == s.applied.theme => Some(("in use", look.text3)),
        _ => None,
    };
    let description = e.description.as_deref().unwrap_or(match e.origin {
        Origin::Bundled => "bundled with Lychgate",
        Origin::Yours => "one of yours",
    });
    let color = if on { look.text } else { look.text2 };
    let name = row()
        .gap(8.0)
        .center_y()
        .child(text(e.id.as_str()).font(mono(13.0)).color(color))
        .children(tag.map(|(t, c)| text(t).font(sans(11.0)).color(c)));
    let thumb = still(look, &e.thumb, e.colors.background, on, 72.0, 45.0);
    // The chosen theme of yours can be deleted, unless it's the last, once a dialog asks.
    let delete = (on && e.origin == Origin::Yours && s.themes.len() > 1).then(|| {
        let id = e.id.clone();
        small(look, "delete".into(), format!("delete {id}"), "delete", move |s| {
            s.deleting = Some(id.clone());
        })
    });
    let key = format!("theme-{}", e.id);
    list_row(look, key, "radio", &e.id, thumb, name, description)
        .checked(on)
        .fill(if on { look.raised } else { Color::TRANSPARENT })
        .on_press(move |s: &mut State| s.select(i))
        .children(delete)
}

/// Asks before deleting a theme of yours, which then goes at once: no Apply, no Revert.
fn deleting(s: &State, look: &Look, id: &str) -> Option<El> {
    let e = s.themes.iter().find(|e| e.id == id)?;
    let about = if e.staged == Some(Staged::New) {
        "It was never added to the login screen, so it's gone for good.".to_string()
    } else {
        let instead = (s.applied.theme == id).then(|| s.instead_of(id)).flatten();
        let instead = instead
            .map(|t| format!(" The login screen shows {t} instead."))
            .unwrap_or_default();
        let at = super::yours().join(id);
        format!("It leaves {} once you enter your password.{instead}", at.display())
    };
    let undo = (e.staged != Some(Staged::New)).then(|| {
        let says = |t: &str, font| text(t).font(font).color(look.text2);
        row()
            .child(says("lychgate rollback", mono(12.0)))
            .child(says(" brings it back.", sans(12.5)))
    });
    let title = format!("Delete {id}?");
    let confirm = button(look, "confirm-delete", "Delete", true, |s, _| s.delete())
        .fill(look.error)
        .border(1.0, look.error)
        .hover(look.error.mix(look.on_accent, 0.12))
        .disabled(s.applying);
    let dialog = col()
        .key("delete-dialog")
        .role("alertdialog")
        .label(title.as_str())
        .modal(true, |s: &mut State| s.deleting = None)
        .w(380.0)
        .padding(22.0)
        .gap(10.0)
        .fill(look.side)
        .radius(12.0)
        .border(1.0, look.line)
        .shadow(8.0, 28.0, Color::BLACK.alpha(0.4))
        .child(text(title).font(strong(15.0)).color(look.text))
        .child(text(about).font(sans(12.5)).color(look.text2).wrap())
        .children(undo)
        .child(
            row()
                .mt(8.0)
                .gap(10.0)
                .justify_end()
                .child(button(look, "cancel-delete", "Cancel", false, |s, _| s.deleting = None))
                .child(confirm),
        );
    Some(
        fill(el().key("delete-veil"))
            .center()
            .fill(Color::BLACK.alpha(0.4))
            .child(dialog),
    )
}

fn new_row(look: &Look) -> El {
    let plus = el().size(72.0, 45.0).radius(5.0).border(1.0, look.line).center();
    let plus = plus.child(text("+").font(mono(18.0)).color(look.text2).a11y_hidden());
    let name = text("New theme…").font(mono(13.0)).color(look.text2);
    let about = "from a picture or GIF of yours";
    list_row(look, "new-theme".into(), "button", "New theme", plus, name, about)
        .on_press(|s: &mut State| s.start_builder())
}

/// A picture's still beside its file's name, a line about it, and what can be done with it.
fn picture_row(look: &Look, thumb: &Pixels, bg: Color, file: &str, about: El, action: Option<El>) -> El {
    let file = text(file).font(mono(12.5)).color(look.text).truncate();
    let info = stack(file, about).children(action.map(|b| row().mt(8.0).child(b)));
    row()
        .px(6.0)
        .gap(12.0)
        .child(still(look, thumb, bg, false, 112.0, 70.0))
        .child(info)
}

/// The picture the chosen theme draws, which you can replace in one of yours.
fn picture_section(look: &Look, e: &Entry) -> Option<El> {
    let file = e.picture.as_deref()?;
    let what = if file.ends_with(".gif") { "a GIF" } else { "a picture" };
    let about = quiet(look, format!("{what}, under the form"));
    let replace = button(look, "replace", "Replace…", false, State::choose_replacement);
    let replace = (e.origin == Origin::Yours).then_some(replace);
    let picture = picture_row(look, &e.picture_thumb, e.colors.background, file, about, replace);
    Some(section(look, "picture", &format!("{} picture", e.id), 10.0).child(picture))
}

/// A small quiet button, read out as `label`: a setting's `reset`, a theme's `delete`.
fn small(look: &Look, key: String, label: String, words: &str, press: impl Fn(&mut State) + 'static) -> El {
    pressable(look, el().key(key), "button", label)
        .h(22.0)
        .px(7.0)
        .radius(5.0)
        .center()
        .on_press(press)
        .child(text(words).font(sans(11.0)).color(look.text3).a11y_hidden())
}

/// A theme's setting: its name and value, then what its shader says of it. The value is
/// dragged sideways, or stepped with the arrow keys (Shift for bigger steps). A dot marks a
/// value Apply would change; `reset` puts it back to the shader's.
fn param(s: &State, look: &Look, o: &Override) -> El {
    let edited = s.edited(o);
    let color = if edited { look.accent } else { look.text };
    let step = o.default.map_or(0.1, f64::abs).max(0.1) / 200.0;
    let (dragged, keyed, reset) = (o.clone(), o.clone(), o.clone());
    let value = el()
        .key(format!("value-{}", o.name))
        .role("slider")
        .label(o.name.as_str())
        .focusable(true)
        .w(64.0)
        .h(26.0)
        .px(8.0)
        .radius(6.0)
        .fill(look.raised)
        .center_y()
        .justify_end()
        .cursor(Cursor::ResizeEw)
        .on_drag(move |s: &mut State, d: &mut Drag, _: &mut Tx| {
            if d.phase == Phase::Down {
                d.data = s.value(&dragged) as f32;
            }
            s.set_param(&dragged, f64::from(d.data) + f64::from(d.dx) * step);
        })
        .on_key(move |s: &mut State, k: &KeyEvent, _| {
            let by = match k.key {
                Key::Right | Key::Up => 1.0,
                Key::Left | Key::Down => -1.0,
                _ => return false,
            };
            let by = by * step * if k.mods.shift { 100.0 } else { 10.0 };
            s.set_param(&keyed, s.value(&keyed) + by);
            true
        })
        .child(text(number(s.value(o))).font(mono(12.5)).color(color).a11y_hidden());
    let reset = (s.is_set(o) && o.default.is_some()).then(|| {
        let (key, label) = (format!("reset-{}", o.name), format!("reset {}", o.name));
        small(look, key, label, "reset", move |s| s.reset(&reset))
    });
    let dot = el()
        .size(5.0, 5.0)
        .radius(2.5)
        .fill(if edited { look.accent } else { Color::TRANSPARENT });
    let top = row()
        .h(30.0)
        .center_y()
        .gap(8.0)
        .child(dot)
        .child(text(o.name.as_str()).font(mono(12.5)).color(look.text).grow(1.0))
        .children(reset)
        .child(value);
    let note = o.note.as_deref().map(|n| quiet(look, n).ml(13.0).mr(72.0).truncate());
    col()
        .key(format!("param-{}", o.name))
        .px(6.0)
        .pb(6.0)
        .child(top)
        .children(note)
}

/// A value as the config file would hold it, in at most three decimals.
fn number(v: f64) -> String {
    format!("{:?}", (v * 1000.0).round() / 1000.0)
}

/// How big the form is drawn: from the screen, or a fixed zoom.
fn size_row(s: &State, look: &Look) -> El {
    let auto = format!(
        "auto draws the form at {}× on this screen",
        Config::default().zoom(s.display.0, s.display.1)
    );
    let mut sizes = vec![None, Some(1.0), Some(1.5), Some(2.0)];
    // A configured size between the chips gets its own, while it's the one chosen.
    if !sizes.contains(&s.draft.scale) {
        sizes.push(s.draft.scale);
    }
    let sizes = sizes.into_iter().map(|k| {
        let label = k.map_or("auto".into(), |k: f32| format!("{k}×"));
        chip(look, format!("size-{label}"), &label, s.draft.scale == k).on_press(move |s: &mut State| s.draft.scale = k)
    });
    col()
        .key("size")
        .gap(8.0)
        .child(row().gap(2.0).children(sizes))
        .children(s.draft.scale.is_none().then(|| quiet(look, auto).ml(4.0)))
}

// ─── The builder ────────────────────────────────────────────────────────────────────────────

/// Making a theme: a picture, how it's drawn, an accent from it, and a name.
fn making(s: &State, look: &Look, b: &Builder) -> Vec<El> {
    let back = pressable(look, row().key("back"), "button", "back to the themes")
        .h(30.0)
        .pl(6.0)
        .pr(10.0)
        .gap(6.0)
        .center_y()
        .radius(7.0)
        .on_press(|s: &mut State| s.close_builder())
        .child(text("‹").font(mono(16.0)).color(look.text2).a11y_hidden())
        .child(text("Themes").font(sans(12.5)).color(look.text2).a11y_hidden());
    let intro = col()
        .gap(4.0)
        .px(6.0)
        .child(text("New theme").font(strong(16.0)).color(look.text))
        .child(
            text("A login screen made from a picture or GIF of yours.")
                .font(sans(12.0))
                .color(look.text3),
        );
    let mut out = vec![
        col().key("builder-top").gap(12.0).child(row().child(back)).child(intro),
        picture_step(look, b),
    ];
    if b.picture.is_some() {
        let add = col()
            .key("step-add")
            .gap(8.0)
            .px(6.0)
            .child(row().child(button(look, "add", "Add to my themes", true, |s, _| s.add_built())))
            .child(quiet(look, "Apply then puts it on the login screen."));
        out.extend([style_step(look, b), accent_step(look, b), name_step(s, look, b), add]);
    }
    out
}

fn picture_step(look: &Look, b: &Builder) -> El {
    let body = match &b.picture {
        Some(p) => {
            let (w, h) = p.size;
            let about = match p.shrunk {
                Some((sw, sh)) => format!("{w} × {h}, drawn at {sw} × {sh}"),
                None => format!("{w} × {h}{}", if p.animated { " · moves" } else { "" }),
            };
            let change = button(look, "change-picture", "Change…", false, State::choose_picture);
            let about = quiet(look, about).wrap();
            picture_row(look, &p.thumb, Color::BLACK, &p.file, about, Some(change))
        }
        None => {
            let none = text("None yet: drop one on the window, or choose one.");
            row().px(6.0).child(none.font(sans(12.0)).color(look.text3))
        }
    };
    section(look, "step-picture", "picture", 10.0)
        .child(body)
        // Paths have no spaces to break at: a long one breaks anywhere, and it can be copied.
        .children(b.error.as_deref().map(|e| {
            let error = text(e).key("builder-error").font(sans(12.0)).color(look.error);
            error.wrap_anywhere().selectable(true).px(6.0)
        }))
}

fn style_step(look: &Look, b: &Builder) -> El {
    let hint = STYLES.iter().find(|s| s.0 == b.style).map_or("", |s| s.2);
    let chips = STYLES.iter().map(|&(style, label, _)| {
        let key = format!("style-{}", label.replace(' ', "-"));
        chip(look, key, label, b.style == style).on_press(move |s: &mut State| s.set_style(style))
    });
    section(look, "step-style", "style", 10.0)
        .child(row().px(6.0).gap(4.0).children(chips))
        .child(quiet(look, hint).px(6.0))
}

fn accent_step(look: &Look, b: &Builder) -> El {
    let palette = b.picture.as_ref().map(|p| p.palette.as_slice()).unwrap_or_default();
    let swatches = palette.iter().enumerate().map(|(i, &c)| {
        let on = i == b.accent;
        let named = builder::hex(c);
        let color = rune::color::hex(&named).unwrap_or(look.accent);
        el().key(format!("accent-{i}"))
            .role("radio")
            .label(named)
            .checked(on)
            .focusable(true)
            .size(28.0, 28.0)
            .radius(14.0)
            .center()
            .border(if on { 2.0 } else { 1.0 }, if on { look.text } else { look.line })
            .cursor(Cursor::Pointer)
            .on_press(move |s: &mut State| s.set_accent(i))
            .child(el().size(18.0, 18.0).radius(9.0).fill(color))
    });
    section(look, "step-accent", "accent", 10.0)
        .child(row().px(6.0).gap(8.0).children(swatches))
        .child(quiet(look, "from the picture: the caret, and the host's name over the form").px(6.0))
}

fn name_step(s: &State, look: &Look, b: &Builder) -> El {
    let id = s.free_id(&b.name(&s.new_name.text));
    let name = text_input(&s.new_name, mono(13.0))
        .key("name")
        .label("the theme's name")
        .single_line()
        .placeholder(b.name(""), look.text3)
        .color(look.text)
        .caret_color(look.accent)
        .mx(6.0)
        .px(10.0)
        .py(8.0)
        .radius(7.0)
        .fill(look.raised)
        .border(1.0, look.line)
        .on_edit(|s: &mut State| &mut s.new_name);
    let path = format!("{}/{id}", super::yours().display());
    section(look, "step-name", "name", 10.0)
        .child(name)
        .child(text(path).font(mono(11.0)).color(look.text3).px(6.0).truncate())
}

// ─── The bar ────────────────────────────────────────────────────────────────────────────────

fn bottom_bar(s: &State, look: &Look) -> El {
    // Why the login screen won't show what's configured, if it won't.
    let problem = s.problem.as_ref().map(|m| {
        row()
            .key("problem")
            .gap(8.0)
            .center_y()
            .shrink()
            .child(el().size(6.0, 6.0).radius(3.0).fill(look.error))
            .child(said(m, look.error))
    });
    let bar = row()
        .key("bottom-bar")
        .h(BAR)
        .px(20.0)
        .center_y()
        .gap(16.0)
        .fill(look.side)
        .border_sides([1.0, 0.0, 0.0, 0.0], look.line);
    match problem {
        Some(p) => bar.justify_between().child(p),
        None => bar.justify_end(),
    }
    .children(commit(s, look))
}

/// A message in the bar: on two lines at most, the rest on hover.
fn said(message: &str, color: Color) -> El {
    text(message)
        .font(sans(12.0))
        .color(color)
        .wrap_anywhere()
        .max_lines(2)
        .help(message)
        .shrink()
        .min_w(0.0)
}

/// What the last Apply came to; then Revert and Apply, once the draft differs from what's
/// installed.
fn commit(s: &State, look: &Look) -> Option<El> {
    let n = s.changes();
    let notice = s.notice.as_ref().map(|n| match n {
        Ok(m) => said(m, look.text2),
        Err(m) => said(m, look.error),
    });
    if n == 0 && !s.applying {
        return notice;
    }
    let count = format!("{n} change{}", if n == 1 { "" } else { "s" });
    let apply = if s.applying { "Applying…" } else { "Apply…" };
    Some(
        row()
            .key("commit")
            .gap(10.0)
            .center_y()
            .shrink()
            .children(notice)
            .child(
                col()
                    .gap(1.0)
                    .child(text(count).font(strong(12.5)).color(look.text))
                    .child(text("shows at the next login").font(sans(11.0)).color(look.text3)),
            )
            .child(button(look, "revert", "Revert", false, |s, _| s.revert()).disabled(s.applying))
            .child(button(look, "apply", apply, true, |s, _| s.apply()).disabled(s.applying)),
    )
}

#[cfg(test)]
mod tests {
    use super::number;

    #[test]
    fn numbers_read_as_the_config_file_has_them() {
        assert_eq!(number(0.07), "0.07");
        assert_eq!(number(60.0), "60.0");
        assert_eq!(number(1.6), "1.6");
        assert_eq!(number(0.12345), "0.123");
    }
}
