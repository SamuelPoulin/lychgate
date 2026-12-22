use crate::login::{Event, Pace, Phase};
use crate::theme;
use rune::tok::{TextStyle, motion};
use rune::{CaretStyle, Color, Cursor, Cx, El, Key, KeyEvent, Live, Tx, col, effect, el, row, text, text_input};

use super::State;
use super::backdrop::BACKDROP;

pub const LOGIN: &str = "login";
/// Shaders get its rect as `lg.field`.
pub const PASSWORD: &str = "password";
const ROWS: [&str; 3] = ["session", LOGIN, PASSWORD];
const SIZE: f32 = 14.0;

fn mono(size: f32) -> TextStyle {
    TextStyle::new(size, 400.0).mono()
}

/// Up, Down and Tab move between rows, as in ly.
fn navigate(from: usize, key: &KeyEvent, tx: &mut Tx) -> bool {
    let to = match key.key {
        Key::Up => from.checked_sub(1),
        Key::Down | Key::Tab => Some(from + 1).filter(|&i| i < ROWS.len()),
        _ => return false,
    };
    if let Some(i) = to {
        tx.focus(ROWS[i], true)
    }
    true
}

/// The theme's colors, as Rune's.
#[derive(Clone, Copy)]
pub struct Palette {
    pub background: Color,
    pub text: Color,
    pub muted: Color,
    pub accent: Color,
    pub panel: Color,
    pub error: Color,
}

impl Palette {
    pub fn new(ui: &theme::Ui) -> Palette {
        let color = |c: &theme::Color| {
            let [r, g, b, a] = c.to_linear_rgba();
            Color { r, g, b, a }
        };
        Palette {
            background: color(&ui.background),
            text: color(&ui.text),
            muted: color(&ui.muted),
            accent: color(&ui.accent),
            panel: color(&ui.panel),
            error: color(&ui.error),
        }
    }
}

/// The login screen's form and bars, drawn `k` times their size: the settings window's preview
/// shrinks them.
pub struct Form<'a> {
    pub k: f32,
    pub ui: &'a Palette,
    pub phase: &'a Phase,
    pub clock: &'a str,
    pub date: &'a str,
    pub host: &'a str,
    pub session: &'a str,
    pub shake: &'a Live<[f32; 2]>,
}

impl Form<'_> {
    pub fn text(&self, words: &str, size: f32, color: Color) -> El {
        text(words).font(mono(size * self.k)).color(color)
    }

    /// On success the form steps aside for the effect.
    fn opacity(&self) -> f32 {
        if matches!(self.phase, Phase::Welcome { .. }) {
            0.0
        } else {
            1.0
        }
    }

    pub fn session(&self) -> El {
        row()
            .gap(8.0 * self.k)
            .child(self.text("<", SIZE, self.ui.muted))
            .child(self.text(self.session, SIZE, self.ui.text))
            .child(self.text(">", SIZE, self.ui.muted))
    }

    /// The clock, the host and the panel with its three rows, then a `hint`.
    pub fn form(&self, session: El, login: El, password: El, hint: Option<El>) -> El {
        let (k, ui) = (self.k, self.ui);
        let line = |label: &str, value: El| {
            row()
                .center_y()
                .child(self.text(label, SIZE, ui.muted).w(96.0 * k))
                .child(value.grow(1.0))
        };
        let checking = *self.phase == Phase::Checking;
        let password = line("password", password)
            .opacity(if checking { 0.45 } else { 1.0 })
            .motion(motion::SNAPPY);
        let panel = col()
            .key("panel")
            .w(400.0 * k)
            .px(20.0 * k)
            .py(16.0 * k)
            .gap(10.0 * k)
            .fill(ui.panel)
            .border(1.0, ui.muted)
            .child(line("session", session))
            .child(line("login", login))
            .child(password);
        let clock = col()
            .center()
            .gap(6.0 * k)
            .child(self.text(self.clock, 44.0, ui.text))
            .child(self.text(self.date, 13.0, ui.muted));
        let login = col()
            .gap(6.0 * k)
            .live_offset(self.shake)
            .child(self.text(self.host, 12.0, ui.accent))
            .child(panel)
            .children(hint);
        col()
            .key("form")
            .center()
            .gap(28.0 * k)
            .opacity(self.opacity())
            .motion(motion::SNAPPY)
            .child(clock)
            .child(login)
    }

    fn bar(&self) -> El {
        let k = self.k;
        let bar = row().gap(16.0 * k).px(10.0 * k).py(6.0 * k);
        bar.fill(self.ui.panel).opacity(self.opacity())
    }

    pub fn footer(&self) -> El {
        let edge = Some(12.0 * self.k);
        self.bar()
            .pin(edge, None, None, edge)
            .child(self.text("F1 shutdown", 11.0, self.ui.muted))
            .child(self.text("F2 reboot", 11.0, self.ui.muted))
    }
}

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    cx.zoom(s.zoom);
    let ui = &s.palette;
    let form = Form {
        k: 1.0,
        ui,
        phase: &s.screen.phase,
        clock: &s.clock,
        date: &s.date,
        host: &s.host,
        session: s.session_name(),
        shake: &s.shake,
    };
    // A terminal's block cursor: a cell wide, blinking.
    let block = CaretStyle {
        width: SIZE * 0.6,
        inset: -SIZE * 0.1,
        radius: 0.0,
        pulse: None,
    };
    let field = |edit, key: &'static str| {
        text_input(edit, mono(SIZE))
            .key(key)
            .single_line()
            .color(ui.text)
            .caret_color(ui.accent)
            .caret_style(block)
            .cursor(Cursor::Hidden)
    };

    let session = form.session().key(ROWS[0]).focusable(true).no_focus_ring().on_key(
        |s: &mut State, key: &KeyEvent, tx: &mut Tx| match key.key {
            Key::Left => {
                s.cycle_session(-1);
                true
            }
            Key::Right => {
                s.cycle_session(1);
                true
            }
            _ => navigate(0, key, tx),
        },
    );
    let login = field(&s.login, ROWS[1])
        .label("Login")
        .on_edit(|s: &mut State| &mut s.login)
        .on_input_key(|_: &mut State, key: &KeyEvent, tx: &mut Tx| navigate(1, key, tx))
        .on_submit(|_: &mut State, tx: &mut Tx| tx.focus(PASSWORD, true));
    let password = field(&s.password, PASSWORD)
        .label("Password")
        .secure()
        .read_only(s.screen.phase == Phase::Checking)
        .on_edit(|s: &mut State| &mut s.password)
        .on_input_change(|s: &mut State, tx: &mut Tx| s.step(Event::Typed, tx))
        .on_input_key(|_: &mut State, key: &KeyEvent, tx: &mut Tx| navigate(2, key, tx))
        .on_submit(|s: &mut State, tx: &mut Tx| s.submit(tx));

    let small = |t: &str, c| form.text(t, 11.0, c);
    let hint = s.hint().map(|h| small(&h, ui.muted));
    let footer = form.footer().children(s.notice.as_deref().map(|n| small(n, ui.error)));
    let locks: Vec<El> = [(s.caps_lock, "caps lock"), (s.num_lock, "num lock")]
        .into_iter()
        .filter(|(on, _)| *on)
        .map(|(_, name)| small(name, ui.accent))
        .collect();

    // The form, on one monitor when the window spans several; the backdrop covers them all.
    let mut screen = col().key("screen").center();
    screen = match s.monitor.map(|px| px.map(|v| v / cx.env().scale)) {
        Some([x, y, w, h]) => screen.absolute(x, y).size(w, h),
        None => screen.pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)),
    };
    screen = screen.child(form.form(session, login, password, hint)).child(footer);
    if !locks.is_empty() {
        screen = screen.child(
            form.bar()
                .key("locks")
                .pin(None, None, Some(12.0), Some(12.0))
                .children(locks),
        )
    }

    // Nothing here is clicked, but moving the mouse still wakes the screen.
    let mut root = col()
        .w_full()
        .h_full()
        .cursor(Cursor::Hidden)
        .on_pointer_move_local(|s: &mut State, _, tx: &mut Tx| {
            if s.wake(tx) == Pace::Live {
                tx.live_only();
            }
        })
        .child(
            effect(BACKDROP)
                .key("backdrop")
                .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)),
        )
        .child(screen);
    // Left alone long enough, the screen goes black and the GPU rests.
    if s.screen.pace() == Pace::Blank {
        root = root.child(
            el().key("blank")
                .fill(Color::BLACK)
                .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)),
        );
    }
    root
}
