//! The login screen, drawn with Rune: `login::Screen` fed with time and keys, and its effects
//! carried out.

mod backdrop;
mod engine;
#[cfg(unix)]
pub mod settings;
mod view;

use std::time::Duration;

use crate::config::Config;
use crate::greetd::{Backend, DEV_PASSWORD, Outcome};
use crate::login::{Effect, Event, Pace, Screen, Signals};
#[cfg(unix)]
use crate::system;
use crate::system::{Last, Session};
#[cfg(unix)]
use crate::theme;
use crate::{files, layers};
use rune::{App, AppSpec, Display, Key, KeyEvent, Latest, Live, TextEdit, Tx};
use zeroize::Zeroizing;

pub struct State {
    pub palette: view::Palette,
    pub screen: Screen,
    /// Whether the theme moves on its own.
    pub animated: bool,
    pub host: String,
    pub sessions: Vec<Session>,
    pub session: usize,
    pub login: TextEdit,
    pub password: TextEdit,
    /// Why something isn't working: a theme that didn't load, a login or power command that failed.
    pub notice: Option<String>,
    pub caps_lock: bool,
    pub num_lock: bool,
    /// Where the form goes, in pixels, when the window spans several monitors.
    pub monitor: Option<[f32; 4]>,
    pub zoom: f32,
    pub clock: String,
    pub date: String,
    pub shake: Live<[f32; 2]>,
    config: Config,
    backend: Backend,
    answer: Latest<Outcome>,
}

/// What the machine offers the screen: from the system in `run`, made up by the web demo.
pub struct Machine {
    pub host: String,
    pub sessions: Vec<Session>,
    /// The user and session to start on.
    pub last: Last,
}

impl State {
    fn new(
        palette: view::Palette,
        config: Config,
        backend: Backend,
        machine: Machine,
        animated: bool,
        notice: Option<String>,
    ) -> State {
        let Machine { host, sessions, last } = machine;
        let session = last
            .session
            .and_then(|id| sessions.iter().position(|s| s.id == id))
            .unwrap_or(0);
        let (mut user, mut host) = (last.user.unwrap_or_default(), host);
        // Screenshots and videos are published: keep this machine's names out of them.
        if rune::is_headless() {
            (user, host) = ("ada".into(), "lychgate".into());
        }
        State {
            palette,
            screen: Screen::new(backend.is_greetd()),
            animated,
            host,
            sessions,
            session,
            login: TextEdit::new(user),
            password: TextEdit::default().secure(),
            notice,
            caps_lock: false,
            num_lock: false,
            monitor: None,
            zoom: 1.0,
            clock: String::new(),
            date: String::new(),
            shake: Live::new([0.0, 0.0]),
            config,
            backend,
            answer: Latest::default(),
        }
    }

    /// The stand-in's password when greetd isn't running us, kept out of published screenshots.
    pub fn hint(&self) -> Option<String> {
        (!self.backend.is_greetd() && !rune::is_headless()).then(|| format!("password: {DEV_PASSWORD}"))
    }

    pub fn session_name(&self) -> &str {
        self.sessions
            .get(self.session)
            .map_or("no sessions found", |s| s.name.as_str())
    }

    pub fn cycle_session(&mut self, step: isize) {
        let n = self.sessions.len().max(1) as isize;
        self.session = (self.session as isize + step).rem_euclid(n) as usize;
    }

    pub fn submit(&mut self, tx: &mut Tx) {
        if self.password.text.is_empty() {
            return;
        }
        if self.login.text.trim().is_empty() {
            tx.focus(view::LOGIN, true);
            return;
        }
        if self.sessions.is_empty() {
            self.notice = Some("no sessions in wayland-sessions".into());
            return;
        }
        self.step(Event::Submit, tx);
    }

    pub fn step(&mut self, event: Event, tx: &mut Tx) {
        for effect in self.screen.step(event) {
            match effect {
                Effect::Login => self.check_password(),
                Effect::ClearPassword => self.password = TextEdit::default().secure(),
                Effect::Notice(notice) => {
                    log::warn!("{notice}");
                    self.notice = Some(notice);
                }
                Effect::ClearNotice => self.notice = None,
                Effect::Quit => tx.quit(),
            }
        }
    }

    /// Asks the backend off the UI thread; `poll` takes the answer.
    fn check_password(&mut self) {
        let user = self.login.text.trim().to_string();
        let password = Zeroizing::new(self.password.text.clone());
        let session = self.sessions[self.session].clone();
        let backend = self.backend.clone();
        self.answer.request((), move |()| {
            let outcome = backend.login(&user, &password, &session);
            if outcome == Outcome::Started
                && backend.is_greetd()
                && let Err(e) = Last::save(&user, &session.id)
            {
                log::warn!("remembering the last login: {e}");
            }
            outcome
        });
    }

    /// A key or the mouse counts as someone being there. Returns the pace it woke from.
    pub fn wake(&mut self, tx: &mut Tx) -> Pace {
        let pace = self.screen.pace();
        // After minutes of black screen, the last frame's time is long gone: use the clock's.
        self.step(Event::Input(tx.clock()), tx);
        pace
    }

    /// The form goes on the primary monitor, else the first; the backdrop covers them all.
    fn place(&mut self, displays: &[Display]) {
        let Some(main) = displays.iter().find(|d| d.primary).or(displays.first()) else {
            return;
        };
        self.zoom = self.config.zoom(main.size.1, main.scale);
        self.monitor = (displays.len() > 1).then(|| {
            let left = displays.iter().map(|d| d.position.0).min().unwrap_or(0);
            let top = displays.iter().map(|d| d.position.1).min().unwrap_or(0);
            let [x, y] = [main.position.0 - left, main.position.1 - top].map(|v| v as f32);
            [x, y, main.size.0 as f32, main.size.1 as f32]
        });
    }
}

impl backdrop::Stage for State {
    fn signals(&self) -> Signals {
        self.screen.signals(self.password.text.chars().count())
    }

    fn monitor(&self) -> Option<[f32; 4]> {
        self.monitor
    }
}

fn poll(s: &mut State, t: f64, tx: &mut Tx) -> bool {
    let pace = s.screen.pace();
    s.step(Event::Tick(t), tx);
    let mut changed = pace != s.screen.pace();
    if let Some(outcome) = s.answer.take() {
        s.step(Event::Answer(outcome), tx);
        changed = true;
    }
    // The keyboard always lands in a field, as in a terminal.
    if tx.focused().is_none() {
        tx.focus(
            if s.login.text.is_empty() {
                view::LOGIN
            } else {
                view::PASSWORD
            },
            false,
        );
        changed = true;
    }
    let now = jiff::ZonedDateTime::now();
    let (clock, date) = (
        now.strftime("%H:%M").to_string(),
        now.strftime("%a %d %b").to_string().to_lowercase(),
    );
    if (&clock, &date) != (&s.clock, &s.date) {
        (s.clock, s.date) = (clock, date);
        changed = true;
    }
    if !rune::is_headless() {
        let locks = tx.key_modifier_state();
        let (caps, num) = (locks.caps_lock(), locks.num_lock());
        changed |= (caps, num) != (s.caps_lock, s.num_lock);
        (s.caps_lock, s.num_lock) = (caps, num);
    }
    s.shake.set([s.screen.shake(), 0.0]);

    // Frames are asked for here rather than by the compositor, so they stop when nothing moves.
    if let Some(dt) = s.screen.frame_interval(s.animated) {
        tx.wake_after(Duration::from_secs_f64(dt));
        return true;
    }
    let to_minute = 60.0 - (now.timestamp().as_millisecond() % 60_000) as f64 / 1000.0;
    if let Some(dt) = s.screen.rest(to_minute) {
        tx.wake_after(Duration::from_secs_f64(dt));
    }
    changed
}

/// Function keys work from anywhere, as in ly.
fn on_key_capture(s: &mut State, key: &KeyEvent, tx: &mut Tx) -> bool {
    let blank = s.wake(tx) == Pace::Blank;
    let cmd = match key.key {
        Key::Function(1) => &s.config.poweroff,
        Key::Function(2) => &s.config.reboot,
        // A key that wakes a black screen only wakes it.
        _ => return blank,
    };
    if let Err(e) = s.backend.power(cmd) {
        log::error!("{e}");
        s.notice = Some(e.to_string());
    }
    true
}

type Scene = (&'static str, fn(&mut State));

const SCENES: &[Scene] = &[
    ("typing", |s| {
        s.password.insert("hunter2");
        s.screen.step(Event::Typed);
    }),
    ("fail", |s| {
        s.screen.step(Event::Answer(Outcome::Denied));
    }),
    ("success", |s| {
        s.screen.step(Event::Answer(Outcome::Started));
    }),
    ("locks", |s| (s.caps_lock, s.num_lock) = (true, true)),
];

#[cfg(unix)]
fn init_logging(greeter: bool) {
    // greetd points the greeter's output at its VT, under cage: log to the journal instead.
    if greeter && let Ok(journal) = systemd_journal_logger::JournalLog::new() {
        let installed = journal.with_syslog_identifier("lychgate".into()).install();
        if installed.is_ok() {
            log::set_max_level(log::LevelFilter::Warn);
            return;
        }
    }
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn,lychgate=info")).init();
}

/// Runs the login screen with the theme named, else the configured one, and the config at
/// `config`, else /etc/lychgate/config.toml. `rune_args` are Rune's flags, e.g. for headless
/// snapshots.
#[cfg(unix)]
pub fn run(theme: Option<String>, config: Option<std::path::PathBuf>, rune_args: Vec<String>) -> anyhow::Result<()> {
    let backend = Backend::from_env();
    let greeter = backend.is_greetd();
    init_logging(greeter);
    let (config, config_error) = match Config::load(config.as_deref()) {
        Ok(config) => (config, None),
        Err(e) => (Config::default(), Some(e.to_string())),
    };
    let name = theme.as_deref().unwrap_or(&config.theme);
    let dir = theme::find(name);
    // A folder's settings are under its name, as a theme's are.
    let id = dir.file_name().map_or(name.into(), |n| n.to_string_lossy());
    let opened = layers::open(&dir, &config.params(&id));
    let gpu = backdrop::gpu_ready();
    let machine = Machine {
        host: system::hostname(),
        sessions: system::sessions(),
        last: if greeter { Last::load() } else { Last::default() },
    };
    start(config, backend, machine, opened, gpu, config_error)
        // As the system greeter it is the whole screen; cage draws no title bar, so neither do we.
        .window_options(rune::WindowOptions {
            borderless: greeter,
            ..Default::default()
        })
        .full_screen(greeter)
        .args(rune_args)
        .run();
    Ok(())
}

/// The login screen, for `run` or an embedder to run. Without a `gpu` the theme is off. `notice`
/// is a problem found before starting.
pub fn start(
    config: Config,
    backend: Backend,
    machine: Machine,
    opened: layers::Opened,
    gpu: bool,
    notice: Option<String>,
) -> App<State> {
    let animated = gpu && opened.animated();
    let notices = [
        opened.error.map(|e| format!("theme: {e}")),
        notice,
        (!gpu).then(|| "no GPU can draw themes here, so the theme is off".to_string()),
    ];
    for notice in notices.iter().flatten() {
        log::error!("{notice}");
    }
    let notice = notices.into_iter().flatten().next();
    let layers::Opened { theme, passes, .. } = opened;

    let mut spec = AppSpec {
        scenes: SCENES,
        poll: Some(poll),
        setup: Some(|s: &mut State, waker| s.answer.set_waker(waker)),
        ..AppSpec::new(
            "Lychgate",
            (1280.0, 800.0),
            || unreachable!("App::init builds the state"),
            view::view,
        )
    };
    if let Some(font) = &theme.ui.font {
        let path = theme.path(&font.file);
        match files::read(&path) {
            // Rune keeps fonts for the life of the process.
            Ok(bytes) => {
                spec.fonts = Box::leak(Box::new([&*bytes.leak()]));
                let family: &'static str = font.family.clone().leak();
                spec.families = (family, family);
            }
            Err(e) => log::error!("{}: {e}", path.display()),
        }
    }
    let palette = view::Palette::new(&theme.ui);
    let backdrop = backdrop::Backdrop::new(backdrop::BACKDROP, view::PASSWORD, passes, &theme.ui);
    let app = App::new(spec);
    let handle = app.handle();
    let place = move || handle.update(|s: &mut State, _| s.place(&rune::displays()));
    let app = app
        .init(move || State::new(palette, config, backend, machine, animated, notice))
        .on_key_capture(on_key_capture)
        .on_ready({
            let place = place.clone();
            move |_| place()
        })
        .on_displays(move |_, _| place());
    if gpu { app.compositor(backdrop) } else { app }
}
