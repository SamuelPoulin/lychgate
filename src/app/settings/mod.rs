//! The settings window: choose the login screen's theme, make one from a picture or a GIF, and
//! tune it, on a live preview drawn by the login screen's own renderer. Nothing here runs as
//! root: Apply hands the change to `lychgate-helper` through pkexec, which has the login
//! screen's user load it before putting it in place (`crate::install`).

mod builder;
mod look;
mod view;

use std::collections::BTreeSet;
use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use rune::{App, AppHandle, AppSpec, FileDialogOptions, Live, Pixels, TextEdit, Titlebar, Tx, WindowOptions};

use super::backdrop::{Backdrop, Stage};
use super::view::Palette;
use crate::assets::upright;
use crate::config::{Config, Params};
use crate::greetd::Outcome;
use crate::install::{Batch, Choices, ThemeFiles};
use crate::layers::{self, Override, Pass};
use crate::login::{Effect, Event, Phase, Screen, Signals, THEME_FPS};
use crate::system;
use crate::theme::{self, Theme, Ui};
use builder::{Builder, Picture, Style};

/// The window's id, as its desktop entry is named.
pub const APP_ID: &str = "io.github.samuelpoulin.Lychgate";
/// The `El::effect` mark of the preview.
pub const PREVIEW: u32 = 2;
/// The preview's password field, whose rect shaders get as `lg.field`.
pub const FIELD: &str = "preview-password";
/// The screen the preview stands for, in points: it is drawn as this screen shrunk.
pub const SCREEN: [f32; 2] = [1280.0, 800.0];
const SIZE: (f32, f32) = (1180.0, 780.0);
pub const RAIL: f32 = 360.0;
pub const BAR: f32 = 56.0;
/// What a theme can draw, as the file chooser and a drop take it.
pub const PICTURES: [&str; 4] = ["png", "jpg", "jpeg", "gif"];

/// Where a theme comes from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Origin {
    Bundled,
    /// In /etc/lychgate/themes, or made here.
    Yours,
}

/// What Apply would install of a theme.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Staged {
    New,
    /// Yours, with its picture replaced here.
    Changed,
}

#[derive(Clone)]
pub struct Entry {
    /// Its folder's name, as config.toml's `theme` names it.
    pub id: String,
    /// Where it's drawn from: its folder, or the window's copy with a change.
    pub dir: PathBuf,
    pub origin: Origin,
    pub colors: Palette,
    /// What it is, in a line, from the top of its theme.toml.
    pub description: Option<String>,
    /// The picture it draws first, as theme.toml names it.
    pub picture: Option<String>,
    pub picture_thumb: Pixels,
    pub params: Vec<Override>,
    pub error: Option<String>,
    /// A still of its login screen, filled in once there is one.
    pub thumb: Pixels,
    pub staged: Option<Staged>,
}

impl Entry {
    fn load(id: String, dir: PathBuf, origin: Origin) -> Entry {
        let theme = Theme::load(&dir).map_err(|e| e.to_string());
        let overrides = |t: &Theme| layers::overrides(t).map_err(|e| e.to_string());
        let params = theme.as_ref().map_err(Clone::clone).and_then(overrides);
        let theme = theme.ok();
        Entry {
            description: Theme::description(&dir),
            colors: Palette::new(theme.as_ref().map_or(&Ui::default(), |t| &t.ui)),
            picture: theme.as_ref().and_then(|t| t.picture()).map(String::from),
            error: params.as_ref().err().cloned(),
            params: params.unwrap_or_default(),
            id,
            dir,
            origin,
            picture_thumb: Pixels::new(),
            thumb: Pixels::new(),
            staged: None,
        }
    }

    /// The same theme read again from `dir`, keeping its stills on show until new ones are drawn.
    fn reread(&self, dir: PathBuf, staged: Option<Staged>) -> Entry {
        let mut fresh = Entry::load(self.id.clone(), dir, self.origin);
        fresh.thumb = self.thumb.clone();
        if fresh.picture == self.picture {
            fresh.picture_thumb = self.picture_thumb.clone();
        }
        fresh.staged = staged;
        fresh
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Scene {
    Idle,
    Typing,
    Fail,
    Success,
}

pub const SCENES: [(Scene, &str); 4] = [
    (Scene::Idle, "idle"),
    (Scene::Typing, "typing"),
    (Scene::Fail, "wrong"),
    (Scene::Success, "right"),
];

pub struct State {
    pub themes: Vec<Entry>,
    /// The theme chosen: on show, unless one is being made.
    pub selected: usize,
    /// /etc/lychgate/config.toml as it is.
    pub applied: Config,
    /// The config as the window has it: what Apply would write.
    pub draft: Config,
    /// The colours of the theme on show: the preview's form, and the window's tint.
    pub colors: Palette,
    pub screen: Screen,
    pub scene: Scene,
    /// Characters in the preview's password field.
    pub chars: usize,
    typed_at: f64,
    pub shake: Live<[f32; 2]>,
    pub clock: String,
    pub date: String,
    pub host: String,
    pub user: String,
    pub session: String,
    /// What the auto size comes to on this machine's main screen.
    pub auto_zoom: f32,
    /// That greetd runs Lychgate and the configured theme loads, or what's wrong.
    pub status: Result<String, String>,
    /// What the last Apply, or something that couldn't be done, came to.
    pub notice: Option<Result<String, String>>,
    /// Glass with rounded corners whatever the desktop: `--glass`, for screenshots of the window
    /// as GNOME shows it, its blur behind it.
    pub glass: bool,
    /// The theme of yours a dialog asks whether to delete.
    pub deleting: Option<String>,
    pub builder: Option<Builder>,
    pub new_name: TextEdit,
    /// The stage's size as laid out: the preview fits in it.
    pub stage: [f32; 2],
    /// Whether a picture is being dragged over the window.
    pub dropping: bool,
    pub applying: bool,
    /// Whether the window is in front: the preview holds still when it isn't.
    focused: bool,
    /// Whether the desktop asks for reduced motion: the preview holds still but for the scenes
    /// played on it.
    reduced: bool,
    handle: Option<AppHandle<State>>,
    /// The theme the preview draws next, for the backdrop to take.
    pending: Option<(Vec<Pass>, Ui)>,
    /// New settings for the theme on show, which the backdrop takes without loading it again.
    retune: Option<Params>,
}

impl Stage for State {
    fn signals(&self) -> Signals {
        self.screen.signals(self.chars)
    }

    fn shrunk_from(&self) -> Option<f32> {
        Some(SCREEN[0])
    }

    fn take_theme(&mut self) -> Option<(Vec<Pass>, Ui)> {
        self.pending.take()
    }

    fn take_params(&mut self) -> Option<Params> {
        self.retune.take()
    }

    fn params_drawn(&mut self, result: Result<(), String>) {
        self.themes[self.selected].error = result.err();
    }

    fn reduced_motion(&mut self, on: bool) {
        self.reduced = on;
    }
}

impl State {
    pub fn entry(&self) -> &Entry {
        &self.themes[self.selected]
    }

    /// A setting of the theme chosen: as the draft sets it, else its shader's default.
    pub fn value(&self, o: &Override) -> f64 {
        let set = self.draft.params.get(&self.entry().id).and_then(|p| p.get(&o.name));
        set.copied().or(o.default).unwrap_or(0.0)
    }

    /// Whether the draft sets this setting differently from config.toml.
    pub fn edited(&self, o: &Override) -> bool {
        let id = &self.entry().id;
        let get = |c: &Config| c.params.get(id).and_then(|p| p.get(&o.name)).copied();
        get(&self.draft) != get(&self.applied)
    }

    /// Whether the draft sets this setting at all, rather than leaving it to its shader.
    pub fn is_set(&self, o: &Override) -> bool {
        let id = &self.entry().id;
        self.draft.params.get(id).is_some_and(|p| p.contains_key(&o.name))
    }

    /// How many things Apply would change: values in config.toml, and themes made or changed.
    pub fn changes(&self) -> usize {
        let staged = self.themes.iter().filter(|e| e.staged.is_some()).count();
        changes(&self.applied, &self.draft) + staged
    }

    pub fn select(&mut self, i: usize) {
        if i >= self.themes.len() {
            return;
        }
        self.selected = i;
        self.draft.theme = self.themes[i].id.clone();
        self.reload();
    }

    pub fn select_named(&mut self, id: &str) {
        if let Some(i) = self.themes.iter().position(|e| e.id == id) {
            self.select(i);
        }
    }

    /// Sets the chosen theme's setting `name`, if it has one.
    pub fn set_named(&mut self, name: &str, v: f64) {
        if let Some(o) = self.entry().params.iter().find(|o| o.name == name).cloned() {
            self.set_param(&o, v);
        }
    }

    /// Sets a setting, leaving it out of config.toml when it's back at its default.
    pub fn set_param(&mut self, o: &Override, v: f64) {
        let v = (v * 1000.0).round() / 1000.0;
        let id = self.entry().id.clone();
        let params = self.draft.params.entry(id.clone()).or_default();
        if Some(v) == o.default {
            params.remove(&o.name);
        } else {
            params.insert(o.name.clone(), v);
        }
        if params.is_empty() {
            self.draft.params.remove(&id);
        }
        // A theme that loaded takes the new value as it is; one that didn't tries again with it.
        if self.entry().error.is_some() {
            self.reload();
        } else {
            self.retune = Some(self.draft.params(&id));
        }
    }

    pub fn reset(&mut self, o: &Override) {
        if let Some(v) = o.default {
            self.set_param(o, v);
        }
    }

    /// The theme the login screen shows if `id` goes: the first other one.
    pub fn instead_of(&self, id: &str) -> Option<&str> {
        self.themes.iter().map(|e| e.id.as_str()).find(|&t| t != id)
    }

    /// Deletes the theme the dialog asked about, at once and with nothing else pending: one made
    /// here from the cache, an installed one through the helper, which keeps it for `lychgate
    /// rollback`. If the login screen shows it, it shows the first other theme instead.
    pub fn delete(&mut self) {
        let Some(id) = self.deleting.take() else { return };
        let Some(e) = self.themes.iter().find(|e| e.id == id) else {
            return;
        };
        if e.staged == Some(Staged::New) {
            return self.forget(&id);
        }
        if self.applying {
            return;
        }
        if rune::is_headless() {
            self.notice = Some(Err("a headless run doesn't delete".into()));
            return;
        }
        let mut next = self.applied.clone();
        let config = (next.theme == id).then(|| {
            next.theme = self.instead_of(&id).unwrap_or_default().to_string();
            next.params.remove(&id);
            draft_toml(&next)
        });
        let batch = Batch {
            config,
            themes: Vec::new(),
            removed: vec![id.clone()],
        };
        let Some(handle) = self.handle.clone() else { return };
        self.applying = true;
        self.notice = None;
        std::thread::spawn(move || {
            let done = as_root("apply", Some(&batch.encode()));
            handle.update(move |s: &mut State, _| {
                s.applying = false;
                let Some(said) = s.noted(done) else { return };
                s.applied = Config::load(None).unwrap_or(next);
                s.forget(&id);
                s.status = status(s);
                s.notice = Some(Ok(format!("{said} · lychgate rollback brings it back")));
            });
        });
    }

    /// Takes `id` off the list, with the window's copy of it and its settings, and shows the
    /// login screen's theme.
    fn forget(&mut self, id: &str) {
        let Some(i) = self.themes.iter().position(|e| e.id == id) else {
            return;
        };
        let e = self.themes.remove(i);
        if e.staged.is_some() {
            let _ = fs::remove_dir_all(&e.dir);
        }
        self.draft.params.remove(id);
        let i = self.themes.iter().position(|t| t.id == self.applied.theme);
        self.select(i.unwrap_or(0));
    }

    /// Forgets every change: config.toml's values, and the themes made or changed here.
    pub fn revert(&mut self) {
        self.draft = self.applied.clone();
        self.themes.retain(|e| e.staged != Some(Staged::New));
        self.unstage();
        let i = self.themes.iter().position(|e| e.id == self.draft.theme);
        self.select(i.unwrap_or(0));
        self.notice = None;
    }

    /// Draws the themes made or changed here from where they're installed, and drops the
    /// window's copies of them.
    fn unstage(&mut self) {
        for e in self.themes.iter_mut().filter(|e| e.staged.is_some()) {
            *e = e.reread(yours().join(&e.id), None);
            fill_stills([&*e]);
        }
        let _ = fs::remove_dir_all(cache_dir().join("staged"));
    }

    /// What `done` holds, else nothing, with why in the bar.
    fn noted<T>(&mut self, done: Result<T, String>) -> Option<T> {
        done.map_err(|e| self.notice = Some(Err(e))).ok()
    }

    /// Hands the change to the helper, which asks for an administrator's password, checks the
    /// change as the login screen's user, and puts it in place. The window stays usable.
    pub fn apply(&mut self) {
        if self.applying {
            return;
        }
        if rune::is_headless() {
            self.notice = Some(Err("a headless run doesn't apply".into()));
            return;
        }
        let Some(batch) = self.noted(self.batch()) else { return };
        let Some(handle) = self.handle.clone() else { return };
        self.applying = true;
        self.notice = None;
        std::thread::spawn(move || {
            let done = as_root("apply", Some(&batch.encode()));
            handle.update(move |s: &mut State, _| s.applied_with(done));
        });
    }

    /// What Apply sends: config.toml's choices if they changed, and every theme made or changed.
    fn batch(&self) -> Result<Batch, String> {
        let config = (changes(&self.applied, &self.draft) > 0).then(|| draft_toml(&self.draft));
        let themes = self
            .themes
            .iter()
            .filter(|e| e.staged.is_some())
            .map(|e| ThemeFiles::read(&e.id, &e.dir).map_err(|err| format!("couldn't read {}: {err}", e.dir.display())))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Batch {
            config,
            themes,
            removed: Vec::new(),
        })
    }

    fn applied_with(&mut self, done: Result<String, String>) {
        self.applying = false;
        let Some(said) = self.noted(done) else { return };
        self.applied = Config::load(None).unwrap_or_else(|_| self.draft.clone());
        // The themes made or changed here are installed now: they're drawn from there.
        self.unstage();
        self.reload();
        self.status = status(self);
        self.notice = Some(Ok(format!("{said} · shows at the next login")));
    }

    /// Opens what's on show as the real login screen, in a window, with the stand-in login and
    /// the draft's settings.
    pub fn try_full_screen(&mut self) {
        // A headless run (snapshots, videos) has no screen to open it on.
        if rune::is_headless() {
            return;
        }
        // The login screen reads the settings under the folder's name: each theme's id, here.
        let dir = self.builder.as_ref().map_or(&self.entry().dir, |b| &b.dir);
        let config = cache_dir().join("try.toml");
        let opened = fs::create_dir_all(cache_dir())
            .and_then(|()| fs::write(&config, draft_toml(&self.draft)))
            .and_then(|()| {
                Command::new(std::env::current_exe()?)
                    .arg("--config")
                    .arg(&config)
                    .arg("--theme")
                    .arg(dir)
                    .spawn()
            })
            .map_err(|e| format!("couldn't open the login screen: {e}"));
        self.noted(opened);
    }

    pub fn play(&mut self, scene: Scene) {
        self.scene = scene;
        self.chars = 0;
        self.typed_at = f64::NEG_INFINITY;
        let event = match scene {
            Scene::Idle | Scene::Typing => Event::Typed,
            Scene::Fail => Event::Answer(Outcome::Denied),
            Scene::Success => Event::Answer(Outcome::Started),
        };
        self.screen.step(event);
    }

    // ─── Making a theme ─────────────────────────────────────────────────────────────────────

    pub fn start_builder(&mut self) {
        self.builder = Some(Builder::new(cache_dir().join("builder")));
        self.new_name = TextEdit::new("");
    }

    pub fn close_builder(&mut self) {
        if let Some(b) = self.builder.take() {
            let _ = fs::remove_dir_all(&b.dir);
        }
        self.reload();
    }

    pub fn choose_picture(&mut self, tx: &mut Tx) {
        pick(tx, "Choose a picture or GIF", State::use_picture);
    }

    /// Asks for a picture to put in the chosen theme, one of yours, in place of its own.
    pub fn choose_replacement(&mut self, tx: &mut Tx) {
        pick(tx, "Replace the theme's picture", State::replace_with);
    }

    pub fn dropped(&mut self, files: &[PathBuf]) {
        self.dropping = false;
        if let Some(path) = files.first() {
            self.use_picture(path.clone());
        }
    }

    pub fn use_picture(&mut self, path: PathBuf) {
        if self.builder.is_none() {
            self.start_builder();
        }
        let picture = Picture::open(&path);
        let Some(b) = self.builder.as_mut() else { return };
        match picture {
            Ok(p) => {
                b.set_picture(p);
                self.build();
            }
            Err(e) => b.error = Some(e),
        }
    }

    pub fn set_style(&mut self, style: Style) {
        if let Some(b) = self.builder.as_mut()
            && b.style != style
        {
            b.style = style;
            self.build();
        }
    }

    pub fn set_accent(&mut self, i: usize) {
        if let Some(b) = self.builder.as_mut()
            && b.accent != i
        {
            b.accent = i;
            self.build();
        }
    }

    /// Writes the theme being made as chosen so far, and shows it.
    fn build(&mut self) {
        let Some(b) = self.builder.as_mut() else { return };
        if let Err(e) = b.write(&self.new_name.text) {
            b.error = Some(e);
            return;
        }
        self.reload();
    }

    /// A folder name for a theme called `name`, free among the themes here.
    pub fn free_id(&self, name: &str) -> String {
        let base = builder::slug(name);
        let taken = |id: &str| self.themes.iter().any(|e| e.id == id);
        let mut id = base.clone();
        let mut n = 2;
        while taken(&id) {
            id = format!("{base}-{n}");
            n += 1;
        }
        id
    }

    /// Adds the theme being made to yours, chosen, for Apply to install.
    pub fn add_built(&mut self) {
        let Some(b) = &self.builder else { return };
        let id = self.free_id(&b.name(&self.new_name.text));
        let dir = cache_dir().join("staged").join(&id);
        let moved = b.write(&self.new_name.text).and_then(|()| {
            let fail = |e: std::io::Error| format!("couldn't keep the theme in {}: {e}", dir.display());
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(cache_dir().join("staged")).map_err(fail)?;
            fs::rename(&b.dir, &dir).map_err(fail)
        });
        if let (Err(e), Some(b)) = (&moved, self.builder.as_mut()) {
            b.error = Some(e.clone());
            return;
        }
        let picture = self.builder.take().and_then(|b| b.picture);
        let thumb = picture.map(|p| p.thumb).unwrap_or_default();
        let mut entry = Entry::load(id.clone(), dir, Origin::Yours);
        entry.staged = Some(Staged::New);
        // Its picture stands in for its login screen until that's drawn.
        if let Some((w, h, rgba)) = thumb.to_rgba() {
            entry.thumb.set(w, h, rgba);
        }
        entry.picture_thumb = thumb;
        fill_stills([&entry]);
        self.themes.push(entry);
        sort(&mut self.themes);
        self.new_name = TextEdit::new("");
        self.select_named(&id);
    }

    /// Puts the picture at `path` in the chosen theme in place of its own: in a copy, which
    /// Apply installs.
    pub fn replace_with(&mut self, path: PathBuf) {
        let e = self.entry();
        let done = Picture::open(&path).and_then(|picture| {
            let dir = e
                .staged
                .map_or_else(|| stage_copy(&e.id, &e.dir), |_| Ok(e.dir.clone()))?;
            builder::replace_picture(&dir, &picture).map(|()| (dir, picture))
        });
        let Some((dir, picture)) = self.noted(done) else { return };
        let e = &mut self.themes[self.selected];
        *e = e.reread(dir, e.staged.or(Some(Staged::Changed)));
        e.picture_thumb = picture.thumb;
        fill_stills([&*e]);
        self.reload();
    }

    /// Loads what's on show for the preview: the theme being made, else the theme chosen with
    /// the draft's settings.
    fn reload(&mut self) {
        let (dir, params) = match &self.builder {
            Some(b) if b.picture.is_some() => (b.dir.clone(), Params::default()),
            // Nothing to show yet: the stage asks for a picture.
            Some(_) => return,
            None => {
                let e = &self.themes[self.selected];
                (e.dir.clone(), self.draft.params(&e.id))
            }
        };
        let opened = layers::open(&dir, &params);
        let error = opened.error.as_ref().map(ToString::to_string);
        match &mut self.builder {
            // The builder's folder is the window's own, in the cache: its files go by their names.
            Some(b) => b.error = error.map(|e| e.replace(&format!("{}/", b.dir.display()), "")),
            None => self.themes[self.selected].error = error,
        }
        self.colors = Palette::new(&opened.theme.ui);
        self.pending = Some((opened.passes, opened.theme.ui));
        // Those settings are in the new passes already, and older ones were for this theme or another.
        self.retune = None;
    }
}

/// How many values differ between `applied` and `draft`: the theme, the size, and every setting
/// of every theme, since Apply writes them all, not only those of the theme on show.
fn changes(applied: &Config, draft: &Config) -> usize {
    let ids: BTreeSet<&String> = applied.params.keys().chain(draft.params.keys()).collect();
    let params = ids.into_iter().map(|id| {
        let (a, d) = (applied.params(id), draft.params(id));
        let names: BTreeSet<&String> = a.keys().chain(d.keys()).collect();
        names.into_iter().filter(|n| a.get(*n) != d.get(*n)).count()
    });
    usize::from(draft.theme != applied.theme) + usize::from(draft.scale != applied.scale) + params.sum::<usize>()
}

/// The draft as the helper takes it: `theme`, `scale` and the params. The helper keeps the rest
/// of config.toml as it is.
fn draft_toml(c: &Config) -> String {
    let (theme, scale, params) = (c.theme.clone(), c.scale, c.params.clone());
    toml::to_string(&Choices { theme, scale, params }).unwrap_or_default()
}

fn cache_dir() -> PathBuf {
    let base = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| Path::new(&h).join(".cache")))
        .unwrap_or_else(std::env::temp_dir);
    base.join("lychgate")
}

fn yours() -> &'static Path {
    Path::new("/etc/lychgate/themes")
}

/// Every theme in the system's folders, the first of each name winning as `theme::find` has it.
fn catalog() -> Vec<Entry> {
    let mut out: Vec<Entry> = Vec::new();
    for root in theme::ROOTS {
        let mine = Path::new(root) == yours();
        let origin = if mine { Origin::Yours } else { Origin::Bundled };
        for dir in fs::read_dir(root).into_iter().flatten().flatten().map(|e| e.path()) {
            let id = dir.file_name().unwrap_or_default().to_string_lossy().into_owned();
            // Not the helper's copies on the way in or out: `.ducks.new`, `.ducks.prev`.
            if !id.starts_with('.') && dir.join(theme::FILE).is_file() && out.iter().all(|e| e.id != id) {
                out.push(Entry::load(id, dir, origin));
            }
        }
    }
    sort(&mut out);
    out
}

/// The bundled themes first, in the order the gallery shows them; then yours, by name.
fn sort(themes: &mut [Entry]) {
    const GALLERY: [&str; 4] = ["candlewake", "rushlight", "hagstone", "plain"];
    let rank = |e: &Entry| match e.origin {
        Origin::Bundled => GALLERY.iter().position(|&id| id == e.id).unwrap_or(GALLERY.len()),
        Origin::Yours => GALLERY.len() + 1,
    };
    themes.sort_by_key(|e| (rank(e), e.id.clone()));
}

/// A copy of an installed theme's folder to change, for Apply to install.
fn stage_copy(id: &str, from: &Path) -> Result<PathBuf, String> {
    let dir = cache_dir().join("staged").join(id);
    let fail = |e: std::io::Error| format!("couldn't copy {id} to change it: {e}");
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).map_err(fail)?;
    for entry in fs::read_dir(from).map_err(fail)? {
        let entry = entry.map_err(fail)?;
        if entry.file_type().map_err(fail)?.is_file() {
            fs::copy(entry.path(), dir.join(entry.file_name())).map_err(fail)?;
        }
    }
    Ok(dir)
}

/// Asks for a picture or GIF with the desktop's file chooser, then hands it to `then`.
fn pick(tx: &mut Tx, title: &str, then: fn(&mut State, PathBuf)) {
    let options = FileDialogOptions {
        title: title.into(),
        ..FileDialogOptions::default()
    }
    .filter("Pictures and GIFs", &PICTURES);
    tx.open_file(options, move |s: &mut State, picked, _| {
        let picked = picked.map_err(|e| format!("couldn't open the file chooser: {e}"));
        if let Some(Some(path)) = s.noted(picked) {
            then(s, path);
        }
    });
}

impl Entry {
    /// Draws its stills: its login screen's from the cache, else by a headless copy of this
    /// program, and its picture's.
    fn draw_stills(&self) {
        if let Some(file) = &self.picture
            && self.picture_thumb.size() == (0, 0)
            && let Some((w, h, rgba)) = decode(&self.dir.join(file), 288, 180)
        {
            self.picture_thumb.set(w, h, rgba);
        }
        let cache = cache_dir().join("thumbs");
        let path = cache.join(format!("{}-{}.png", self.id, stamp(&self.dir)));
        if !path.is_file() && fs::create_dir_all(&cache).is_ok() && snap(&self.dir, &path) {
            prune(&cache, &self.id, &path);
        }
        if let Some((w, h, rgba)) = decode(&path, 640, 400) {
            self.thumb.set(w, h, rgba);
        }
    }
}

/// Fills themes' stills in the background, at once in a headless run (for screenshots).
fn fill_stills<'a>(themes: impl IntoIterator<Item = &'a Entry>) {
    let themes: Vec<Entry> = themes.into_iter().cloned().collect();
    let fill = move || themes.iter().for_each(Entry::draw_stills);
    if rune::is_headless() {
        fill();
    } else {
        std::thread::spawn(fill);
    }
}

/// A stamp of a folder's files, their names, sizes and times: a still drawn from the folder is
/// stale once it changes.
fn stamp(dir: &Path) -> String {
    let mut files: Vec<_> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let meta = e.metadata().ok()?;
            Some((e.file_name(), meta.len(), meta.modified().ok()?))
        })
        .collect();
    files.sort();
    // The same from one run to the next, if not from one build of lychgate to the next.
    let mut hash = DefaultHasher::new();
    files.hash(&mut hash);
    format!("{:016x}", hash.finish())
}

/// Draws the theme in `dir` to `path` as the login screen shows it, with a headless copy of this
/// program.
fn snap(dir: &Path, path: &Path) -> bool {
    let Ok(me) = std::env::current_exe() else { return false };
    let mut snap = Command::new(me);
    snap.arg("--theme").arg(dir).arg("--snap").arg(path);
    snap.args(["--at", "2.5", "--size", "1280x800", "--scale", "1"]);
    // Quietly: it reports its frame times on stderr.
    snap.output().is_ok_and(|o| o.status.success())
}

fn prune(cache: &Path, id: &str, keep: &Path) {
    for entry in fs::read_dir(cache).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.rsplit_once('-').is_some_and(|(of, _)| of == id) && entry.path() != keep {
            let _ = fs::remove_file(entry.path());
        }
    }
}

/// The picture at `path`, upright as the login screen draws it, fit in `w` by `h`.
fn decode(path: &Path, w: u32, h: u32) -> Option<(u32, u32, Vec<u8>)> {
    let reader = image::ImageReader::open(path).ok()?.with_guessed_format().ok()?;
    let image = upright(reader.into_decoder().ok()?).ok()?.thumbnail(w, h).to_rgba8();
    Some((image.width(), image.height(), image.into_raw()))
}

/// Whether greetd runs Lychgate and the configured theme loads, in one line, or the problem and
/// its fix.
fn status(s: &State) -> Result<String, String> {
    let theme = &s.applied.theme;
    let entry = s.themes.iter().find(|e| &e.id == theme);
    let dm = fs::read_link("/etc/systemd/system/display-manager.service")
        .is_ok_and(|p| p.to_string_lossy().contains("greetd"));
    let runs = fs::read_to_string("/etc/greetd/config.toml").is_ok_and(|t| t.contains("lychgate"));
    match (dm, runs, entry.and_then(|e| e.error.as_ref())) {
        (false, _, _) => Err("greetd isn't the login manager: sudo systemctl enable greetd".into()),
        (_, false, _) => Err("greetd doesn't run lychgate: run scripts/install.sh".into()),
        (_, _, Some(e)) => Err(format!("{theme} can't load, so the login screen is plain: {e}")),
        _ => Ok(format!("greetd runs lychgate · {theme} loads")),
    }
}

/// lychgate-helper: installed in lychgate's lib folder, or beside lychgate as cargo builds it.
fn helper() -> Option<PathBuf> {
    let me = std::env::current_exe().ok()?;
    let bin = me.parent()?;
    let found = [bin.join("../lib/lychgate/lychgate-helper"), bin.join("lychgate-helper")]
        .into_iter()
        .find(|p| p.is_file())?;
    // As polkit's policy names it: /usr/local/lib/…, not /usr/local/bin/../lib/….
    Some(found.canonicalize().unwrap_or(found))
}

/// Runs the helper as root through pkexec, which asks for an administrator's password: `verb`,
/// with `input` on its stdin, else the terminal's. What it said, or why it didn't.
fn as_root(verb: &str, input: Option<&[u8]>) -> Result<String, String> {
    let helper = helper().ok_or("lychgate-helper isn't installed beside lychgate: run scripts/install.sh")?;
    let mut child = Command::new("pkexec")
        .arg(&helper)
        .arg(verb)
        .stdin(input.map_or_else(Stdio::inherit, |_| Stdio::piped()))
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("couldn't run pkexec: {e}"))?;
    if let (Some(mut stdin), Some(input)) = (child.stdin.take(), input) {
        // A dismissed password dialog closes the pipe unread; the exit code says so below.
        let _ = stdin.write_all(input);
    }
    let out = child.wait_with_output().map_err(|e| format!("pkexec: {e}"))?;
    let said = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let e = String::from_utf8_lossy(&out.stderr).trim().to_string();
    match out.status.code() {
        Some(0) => Ok(said),
        Some(126) => Err("not applied: the password dialog was closed".into()),
        // pkexec's own failures, no polkit agent or no permission: "Error executing…: Not authorized".
        Some(127) => {
            let first = e.lines().next().unwrap_or("not authorized");
            Err(format!("not applied: {}", first.rsplit(": ").next().unwrap_or(first)))
        }
        _ if e.is_empty() => Err(format!("the helper failed ({})", out.status)),
        _ => Err(e),
    }
}

/// `lychgate rollback`: undoes the settings window's last change, or redoes it if it was undone.
pub fn rollback() -> anyhow::Result<()> {
    let said = as_root("rollback", None).map_err(anyhow::Error::msg)?;
    println!("{said}");
    Ok(())
}

fn poll(s: &mut State, t: f64, tx: &mut Tx) -> bool {
    // Behind other windows the preview holds still, and asks for no frames until it's in front;
    // with reduced motion it moves only to play a scene.
    if !s.focused || (s.reduced && s.scene == Scene::Idle) {
        return false;
    }
    for effect in s.screen.step(Event::Tick(t)) {
        if effect == Effect::ClearPassword {
            s.chars = 0;
        }
    }
    // The preview stays live while the window is open: it never goes still as the greeter does.
    s.screen.step(Event::Input(t));
    // The typing scene types a password a letter at a time, then starts over.
    if s.scene == Scene::Typing && t - s.typed_at > 0.13 {
        if s.chars < 9 {
            s.chars += 1;
            s.screen.step(Event::Typed);
            s.typed_at = t;
        } else if t - s.typed_at > 1.6 {
            s.chars = 0;
            s.typed_at = t;
        }
    }
    // The effects play once; then the screen is back where it was.
    match (s.scene, s.screen.phase) {
        (Scene::Fail, Phase::Failed { at }) if t - at > 1.6 => s.scene = Scene::Idle,
        (Scene::Success, Phase::Idle) => s.scene = Scene::Idle,
        _ => {}
    }
    s.shake.set([s.screen.shake() * 0.5, 0.0]);
    let now = jiff::ZonedDateTime::now();
    s.clock = now.strftime("%H:%M").to_string();
    s.date = now.strftime("%a %d %b").to_string().to_lowercase();
    tx.wake_after(Duration::from_secs_f64(1.0 / THEME_FPS));
    true
}

type Scenario = (&'static str, fn(&mut State));

/// States to open on, for screenshots: `--scene <name>`, with Rune's `--theme light` for the light
/// look, and `--glass` for the window as a desktop that blurs behind it shows it.
const SCENARIOS: &[Scenario] = &[
    ("typing", |s| s.play(Scene::Typing)),
    ("wrong", |s| s.play(Scene::Fail)),
    ("right", |s| s.play(Scene::Success)),
    ("candlewake", |s| {
        s.select_named("candlewake");
        s.play(Scene::Typing);
    }),
    ("hagstone", |s| {
        s.select_named("hagstone");
        s.set_named("ROLL", 0.6);
    }),
    ("builder-empty", |s| s.start_builder()),
    ("builder", building),
    ("builder-picture", |s| {
        s.use_picture(PathBuf::from("docs/showcase/picture/wallpaper.jpg"));
        s.new_name = TextEdit::new("Bathhouse");
        s.play(Scene::Typing);
    }),
    ("added", |s| {
        building(s);
        s.add_built();
    }),
];

/// A theme being made from the showcase's GIF, as characters, named.
fn building(s: &mut State) {
    s.use_picture(PathBuf::from("docs/showcase/gif/ducks.gif"));
    s.set_style(Style::Graded);
    s.new_name = TextEdit::new("Pond");
    s.play(Scene::Typing);
}

pub fn run(rune_args: Vec<String>) -> anyhow::Result<()> {
    let _ = env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn")).try_init();
    let applied = Config::load(None).unwrap_or_default();
    let themes = catalog();
    if themes.is_empty() {
        anyhow::bail!("no themes in {}", theme::ROOTS.join(", "));
    }
    fill_stills(&themes);
    let selected = themes.iter().position(|e| e.id == applied.theme).unwrap_or(0);
    // Stand-ins in screenshots, else this machine's.
    let (host, user, session) = if rune::is_headless() {
        ("lychgate".into(), "ada".into(), "GNOME".into())
    } else {
        let session = system::sessions().first().map(|s| s.name.clone());
        let session = session.unwrap_or_else(|| "no sessions found".into());
        (system::hostname(), std::env::var("USER").unwrap_or_default(), session)
    };
    let colors = themes[selected].colors;
    let mut state = State {
        themes,
        selected,
        draft: applied.clone(),
        applied,
        colors,
        screen: Screen::new(false),
        scene: Scene::Idle,
        chars: 0,
        typed_at: f64::NEG_INFINITY,
        shake: Live::new([0.0, 0.0]),
        clock: String::new(),
        date: String::new(),
        host,
        user,
        session,
        auto_zoom: 1.0,
        status: Ok(String::new()),
        notice: None,
        glass: rune_args.iter().any(|a| a == "--glass"),
        deleting: None,
        builder: None,
        new_name: TextEdit::new(""),
        stage: [SIZE.0 - RAIL, SIZE.1 - look::HEADER - BAR],
        dropping: false,
        applying: false,
        focused: true,
        reduced: false,
        handle: None,
        pending: None,
        retune: None,
    };
    state.select(selected);
    state.status = status(&state);

    rune::set_app_id(APP_ID);
    let spec = AppSpec {
        scenes: SCENARIOS,
        poll: Some(poll),
        min_size: Some((900.0, 600.0)),
        ..AppSpec::new(
            "Lychgate",
            SIZE,
            || unreachable!("App::init builds the state"),
            view::view,
        )
    };
    let backdrop = Backdrop::new(PREVIEW, FIELD, vec![], &Ui::default());
    let app = App::new(spec);
    state.handle = Some(app.handle());
    let handle = app.handle();
    // What the auto size comes to, from the main screen as the login screen measures it.
    let measure = move || {
        handle.update(|s: &mut State, _| {
            let displays = rune::displays();
            if let Some(main) = displays.iter().find(|d| d.primary).or(displays.first()) {
                s.auto_zoom = Config::default().zoom(main.size.1, main.scale);
            }
        })
    };
    app.init(move || state)
        .titlebar(Titlebar::new(look::HEADER))
        // See-through, for the glass and the rounded corners: the view keeps it opaque elsewhere.
        .window_options(WindowOptions {
            transparent: true,
            ..WindowOptions::default()
        })
        .on_ready(move |_| measure())
        .compositor(backdrop)
        .args(rune_args)
        .run();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changes_count_what_apply_writes_for_every_theme() {
        let applied = Config {
            theme: "ducks".into(),
            ..Config::default()
        };
        let mut draft = applied.clone();
        draft.params.insert("ducks".into(), [("BLACK".into(), 0.12)].into());
        assert_eq!(changes(&applied, &draft), 1);
        // Showing another theme keeps the edit to the first, and Apply writes both.
        draft.theme = "candlewake".into();
        assert_eq!(changes(&applied, &draft), 2);
        assert!(draft_toml(&draft).contains("[params.ducks]\nBLACK = 0.12"));
        assert_eq!(changes(&applied, &applied.clone()), 0);
    }

    #[test]
    fn the_draft_reads_as_the_helper_takes_it() {
        let mut draft = Config {
            theme: "my-ducks".into(),
            scale: Some(1.5),
            ..Config::default()
        };
        // A whole number stays a float, as the shader's override is one.
        draft.params.insert("my-ducks".into(), [("WIDE".into(), 60.0)].into());
        let choices = crate::install::Choices::parse(&draft_toml(&draft)).expect("the helper reads the draft");
        assert_eq!(choices.theme, "my-ducks");
        assert_eq!(choices.scale, Some(1.5));
        assert_eq!(choices.params["my-ducks"]["WIDE"], 60.0);
        assert!(draft_toml(&draft).contains("WIDE = 60.0"));
    }

    #[test]
    fn a_still_is_stale_once_its_folder_changes() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        fs::write(dir.join("theme.toml"), "a").unwrap();
        let first = stamp(dir);
        assert_eq!(stamp(dir), first);
        fs::write(dir.join("picture.png"), "b").unwrap();
        assert_ne!(stamp(dir), first);
    }
}
