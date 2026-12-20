//! Changing the login screen as root: what `lychgate-helper` does once polkit has had an
//! administrator's password.
//!
//! The settings window runs as you and can't write /etc. It hands the helper a [`Batch`] on
//! stdin: config.toml's new choices and themes to add, replace or remove. Nothing in it is trusted.
//! Names must match strict patterns, sizes are capped, files only ever go into /etc/lychgate, and
//! F1 and F2's commands can't be set at all. Before anything takes effect, the login screen's own
//! user runs `lychgate check` on the result, so a theme it couldn't read or load never goes live;
//! the pictures and shaders are only ever decoded as that user, never as root. What a change
//! replaces is kept as `.prev`, and `lychgate rollback` swaps it back.

use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde::{Deserialize, Serialize};

use crate::config::{Config, Params};
use crate::theme::{self, Theme};

type Res<T> = std::result::Result<T, String>;

const MAGIC: &str = "lychgate-batch 1";
/// The most a batch may hold: a few themes with a large GIF each.
pub const MAX_BATCH: usize = 96 << 20;
const MAX_CONFIG: usize = 64 << 10;
const MAX_THEMES: usize = 8;
const MAX_REMOVED: usize = 64;
const MAX_FILES: usize = 32;
const MAX_LINE: usize = 256;
/// The kinds of file a theme may hold, by extension.
const KINDS: &[&str] = &["toml", "wgsl", "png", "jpg", "jpeg", "gif", "ttf", "otf"];

/// Whether `s` is at most `max` bytes, starts with a character `first` takes, and goes on with
/// ones `rest` takes.
fn spelled(s: &str, max: usize, first: impl Fn(char) -> bool, rest: impl Fn(char) -> bool) -> bool {
    let mut chars = s.chars();
    s.len() <= max && chars.next().is_some_and(first) && chars.all(rest)
}

/// A theme's folder name: lowercase letters, digits, `.`, `_` and `-`, starting with a letter or
/// a digit, so it can't name a hidden file or a path.
pub fn valid_id(id: &str) -> bool {
    let plain = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit();
    spelled(id, 64, plain, |c| plain(c) || matches!(c, '.' | '_' | '-'))
}

/// A file in a theme: a plain name ending in one of the kinds a theme uses, and theme.toml the
/// only TOML.
pub fn valid_file(name: &str) -> bool {
    let plain = |c: char| c.is_ascii_alphanumeric();
    let kind = name.rsplit_once('.').map(|(_, ext)| ext.to_ascii_lowercase());
    spelled(name, 128, plain, |c| plain(c) || matches!(c, '.' | '_' | '-'))
        && match kind.as_deref() {
            Some("toml") => name == theme::FILE,
            Some(ext) => KINDS.contains(&ext),
            None => false,
        }
}

/// A setting's name, spelled as a WGSL identifier.
fn valid_param(name: &str) -> bool {
    let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    spelled(name, 64, |c| word(c) && !c.is_ascii_digit(), word)
}

#[derive(Debug, Default, PartialEq)]
pub struct Batch {
    /// config.toml's new choices, as [`Choices`] reads them.
    pub config: Option<String>,
    /// Themes to put in /etc/lychgate/themes, each replacing any of the same name.
    pub themes: Vec<ThemeFiles>,
    /// Themes to take out of /etc/lychgate/themes, by name.
    pub removed: Vec<String>,
}

/// A theme as a batch carries it: its folder's name and its files.
#[derive(Debug, PartialEq)]
pub struct ThemeFiles {
    pub id: String,
    pub files: Vec<(String, Vec<u8>)>,
}

impl ThemeFiles {
    /// A theme folder's files, those a batch can carry: anything else isn't the theme's.
    pub fn read(id: &str, dir: &Path) -> io::Result<ThemeFiles> {
        let mut files = Vec::new();
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if entry.file_type()?.is_file() && valid_file(&name) {
                files.push((name, fs::read(entry.path())?));
            }
        }
        files.sort();
        Ok(ThemeFiles { id: id.into(), files })
    }
}

impl Batch {
    /// The batch as the helper reads it on stdin: a line per part, then its bytes.
    pub fn encode(&self) -> Vec<u8> {
        let mut out = format!("{MAGIC}\n").into_bytes();
        if let Some(text) = &self.config {
            out.extend(format!("config {}\n", text.len()).bytes());
            out.extend(text.as_bytes());
        }
        for t in &self.themes {
            out.extend(format!("theme {}\n", t.id).bytes());
            for (name, bytes) in &t.files {
                out.extend(format!("file {name} {}\n", bytes.len()).bytes());
                out.extend(bytes);
            }
        }
        for id in &self.removed {
            out.extend(format!("remove {id}\n").bytes());
        }
        out.extend(b"end\n");
        out
    }

    /// Reads a batch, refusing anything but well-formed parts with plain names and sizes in
    /// bounds.
    pub fn decode(bytes: &[u8]) -> Res<Batch> {
        if bytes.len() > MAX_BATCH {
            return Err(format!("the change is over {} MB", MAX_BATCH >> 20));
        }
        let mut r = Reader { bytes, at: 0 };
        if r.line()? != MAGIC {
            return Err("that isn't a batch from the settings window".into());
        }
        let mut batch = Batch::default();
        loop {
            let line = r.line()?;
            let words: Vec<&str> = line.split(' ').collect();
            match words.as_slice() {
                ["config", len] => {
                    if batch.config.is_some() {
                        return Err("the batch has two configs".into());
                    }
                    let bytes = r.take(size(len, MAX_CONFIG)?)?;
                    let text = String::from_utf8(bytes.to_vec()).map_err(|_| "the config isn't UTF-8")?;
                    batch.config = Some(text);
                }
                ["theme", id] => {
                    if !valid_id(id) {
                        return Err(format!("{id:?} isn't a theme name"));
                    }
                    if batch.themes.len() == MAX_THEMES || batch.themes.iter().any(|t| t.id == *id) {
                        return Err(format!("too many themes, or {id} twice"));
                    }
                    batch.themes.push(ThemeFiles {
                        id: id.to_string(),
                        files: Vec::new(),
                    });
                }
                ["file", name, len] => {
                    let Some(theme) = batch.themes.last_mut() else {
                        return Err("a file before any theme".into());
                    };
                    if !valid_file(name) {
                        return Err(format!("{name:?} isn't a file a theme can hold"));
                    }
                    if theme.files.len() == MAX_FILES || theme.files.iter().any(|(n, _)| n == name) {
                        return Err(format!("{}: too many files, or {name} twice", theme.id));
                    }
                    let bytes = r.take(size(len, MAX_BATCH)?)?;
                    theme.files.push((name.to_string(), bytes.to_vec()));
                }
                ["remove", id] => {
                    if !valid_id(id) {
                        return Err(format!("{id:?} isn't a theme name"));
                    }
                    if batch.removed.len() == MAX_REMOVED || batch.removed.iter().any(|r| r == id) {
                        return Err(format!("too many themes to remove, or {id} twice"));
                    }
                    batch.removed.push(id.to_string());
                }
                ["end"] => break,
                _ => return Err(format!("unexpected {line:?} in the batch")),
            }
        }
        if r.at != bytes.len() {
            return Err("the batch goes on after its end".into());
        }
        let whole = |t: &&ThemeFiles| t.files.iter().any(|(n, _)| n == theme::FILE);
        if let Some(t) = batch.themes.iter().find(|t| !whole(t)) {
            return Err(format!("{} has no {}", t.id, theme::FILE));
        }
        if let Some(t) = batch.themes.iter().find(|t| batch.removed.contains(&t.id)) {
            return Err(format!("{} is both added and removed", t.id));
        }
        Ok(batch)
    }
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    /// The next line, which must be short printable ASCII.
    fn line(&mut self) -> Res<&'a str> {
        let rest = &self.bytes[self.at..];
        let end = rest
            .iter()
            .take(MAX_LINE)
            .position(|&b| b == b'\n')
            .ok_or("the batch is cut short")?;
        let line = &rest[..end];
        if !line.iter().all(|b| b.is_ascii_graphic() || *b == b' ') {
            return Err("the batch has a garbled line".into());
        }
        self.at += end + 1;
        Ok(std::str::from_utf8(line).expect("ASCII is UTF-8"))
    }

    fn take(&mut self, n: usize) -> Res<&'a [u8]> {
        let bytes = self.bytes.get(self.at..self.at + n).ok_or("the batch is cut short")?;
        self.at += n;
        Ok(bytes)
    }
}

fn size(text: &str, max: usize) -> Res<usize> {
    let n: usize = text.parse().map_err(|_| format!("{text:?} isn't a size"))?;
    if n > max {
        return Err(format!("a part of {n} bytes is over the {max} allowed"));
    }
    Ok(n)
}

/// The choices the window may make in config.toml. F1 and F2's commands aren't among them: they
/// run at the login screen, so they stay in the file, for whoever edits it.
#[derive(Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Choices {
    pub theme: String,
    #[serde(default)]
    pub scale: Option<f32>,
    #[serde(default)]
    pub params: BTreeMap<String, Params>,
}

impl Choices {
    pub fn parse(text: &str) -> Res<Choices> {
        let c: Choices = toml::from_str(text).map_err(|e| format!("the new settings don't read: {e}"))?;
        if !valid_id(&c.theme) {
            return Err(format!("{:?} isn't a theme name", c.theme));
        }
        if let Some(k) = c.scale
            && !(0.5..=4.0).contains(&k)
        {
            return Err(format!("a size of {k} isn't between 0.5 and 4"));
        }
        for (theme, params) in &c.params {
            if !valid_id(theme) {
                return Err(format!("{theme:?} isn't a theme name"));
            }
            if let Some((name, v)) = params.iter().find(|(n, v)| !valid_param(n) || !v.is_finite()) {
                return Err(format!("{theme}: {name} = {v} isn't a setting"));
            }
        }
        Ok(c)
    }

    /// config.toml as `current` has it, with these choices made: its comments, F1 and F2, and
    /// anything else left as they were.
    pub fn merge(&self, current: &str) -> Res<String> {
        let mut doc: toml_edit::DocumentMut = current
            .parse()
            .map_err(|e| format!("config.toml isn't TOML, so it can't be changed safely: {e}"))?;
        doc["theme"] = toml_edit::value(self.theme.as_str());
        match self.scale {
            // As the window shows it: 1.1, not the f32's 1.100000023841858.
            Some(k) => doc["scale"] = toml_edit::value(format!("{k}").parse::<f64>().unwrap_or(f64::from(k))),
            None => {
                doc.remove("scale");
            }
        }
        if self.params.is_empty() {
            doc.remove("params");
            return Ok(doc.to_string());
        }
        if !doc.get("params").is_some_and(toml_edit::Item::is_table) {
            let mut table = toml_edit::Table::new();
            table.set_implicit(true);
            doc["params"] = toml_edit::Item::Table(table);
        }
        let params = doc["params"].as_table_mut().expect("made a table above");
        params.retain(|k, _| self.params.contains_key(k));
        for (theme, values) in &self.params {
            if !params.get(theme).is_some_and(toml_edit::Item::is_table) {
                params[theme.as_str()] = toml_edit::table();
            }
            let table = params[theme.as_str()].as_table_mut().expect("made a table above");
            table.retain(|k, _| values.contains_key(k));
            for (name, v) in values {
                match table.get_mut(name).and_then(toml_edit::Item::as_value_mut) {
                    Some(old) => replace_value(old, *v),
                    None => table[name.as_str()] = toml_edit::value(*v),
                }
            }
        }
        Ok(doc.to_string())
    }
}

/// Puts `new` in `old`'s place, keeping the spaces and the comment around it.
pub fn replace_value(old: &mut toml_edit::Value, new: impl Into<toml_edit::Value>) {
    let decor = old.decor().clone();
    *old = new.into();
    *old.decor_mut() = decor;
}

/// Where the system keeps Lychgate's files. Tests point it at a scratch folder.
pub struct Paths {
    /// config.toml and `themes/`, the themes you've added.
    pub etc: PathBuf,
    pub bundled: PathBuf,
}

impl Paths {
    pub fn system() -> Paths {
        Paths {
            etc: PathBuf::from("/etc/lychgate"),
            bundled: PathBuf::from("/usr/share/lychgate/themes"),
        }
    }

    fn config(&self) -> PathBuf {
        self.etc.join("config.toml")
    }

    fn themes(&self) -> PathBuf {
        self.etc.join("themes")
    }

    /// An installed theme's folder: yours, else a bundled one. Never a folder relative to where
    /// the helper runs, as `theme::find` would allow.
    fn installed(&self, id: &str) -> Option<PathBuf> {
        [self.themes(), self.bundled.clone()]
            .into_iter()
            .map(|root| root.join(id))
            .find(|dir| dir.join(theme::FILE).is_file())
    }
}

/// Whether the login screen would show theme `id` from `dir` with config `config`.
pub type Check<'a> = &'a dyn Fn(&Path, &str, &Path) -> Res<()>;

/// `lychgate check`, run as the user greetd starts the login screen as, with the binary it
/// starts: a theme that user can't read or load is caught before it's in use.
pub struct AsGreeter {
    pub lychgate: PathBuf,
    pub user: String,
}

impl AsGreeter {
    /// From greetd's config: the login screen's command and user.
    pub fn from_greetd() -> Res<AsGreeter> {
        #[derive(Deserialize)]
        struct Greetd {
            default_session: Session,
        }
        #[derive(Deserialize)]
        struct Session {
            command: String,
            user: Option<String>,
        }
        let path = "/etc/greetd/config.toml";
        let text = fs::read_to_string(path).map_err(|e| format!("can't read {path}: {e}"))?;
        let greetd: Greetd = toml::from_str(&text).map_err(|e| format!("{path} doesn't read: {e}"))?;
        let user = greetd.default_session.user.unwrap_or_else(|| "greeter".into());
        let plain = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '_' | '-');
        if !spelled(&user, 32, plain, plain) {
            return Err(format!("greetd's user {user:?} isn't a plain user name"));
        }
        let named = shlex::split(&greetd.default_session.command)
            .and_then(|words| words.into_iter().next())
            .map(PathBuf::from)
            .filter(|p| p.is_absolute() && p.file_name().is_some_and(|n| n == "lychgate") && p.is_file());
        let usual = ["/usr/local/bin/lychgate", "/usr/bin/lychgate"].map(PathBuf::from);
        let lychgate = named
            .or_else(|| usual.into_iter().find(|p| p.is_file()))
            .ok_or("greetd doesn't start lychgate, so its themes can't be checked")?;
        Ok(AsGreeter { lychgate, user })
    }

    /// Whether the login screen would show theme `id` from `dir` with config `config`.
    pub fn check(&self, config: &Path, id: &str, dir: &Path) -> Res<()> {
        let runuser = ["/usr/bin/runuser", "/usr/sbin/runuser", "/sbin/runuser", "/bin/runuser"]
            .into_iter()
            .find(|p| Path::new(p).is_file())
            .ok_or("runuser isn't installed, so the login screen's user can't check the change")?;
        let out = Command::new(runuser)
            .args(["-u", &self.user, "--"])
            .arg(&self.lychgate)
            .arg("check")
            .arg("--config")
            .arg(config)
            .arg("--id")
            .arg(id)
            .arg(dir)
            .env_clear()
            .env("PATH", "/usr/local/bin:/usr/bin:/bin")
            .stdin(Stdio::null())
            .output()
            .map_err(|e| format!("couldn't run the check: {e}"))?;
        if out.status.success() {
            return Ok(());
        }
        // Lychgate's errors give their causes on the first line; anyhow repeats them below it.
        let said = String::from_utf8_lossy(&out.stderr);
        let said = said.lines().next().unwrap_or_default().trim_start_matches("Error: ");
        Err(format!("the login screen couldn't load {id}: {said}"))
    }
}

/// Makes a batch's change: the themes, then config.toml, each only once the login screen's user
/// has loaded the result, and the themes removed set aside to roll back to. On any failure
/// nothing has changed, short of a crash while it goes in.
pub fn apply(paths: &Paths, batch: &Batch, check: Check) -> Res<String> {
    let choices = batch.config.as_deref().map(Choices::parse).transpose()?;
    if choices.is_none() && batch.themes.is_empty() && batch.removed.is_empty() {
        return Err("there's nothing to change".into());
    }
    let themes = paths.themes();
    let made = fs::DirBuilder::new().recursive(true).mode(0o755).create(&themes);
    made.map_err(|e| format!("can't make {}: {e}", themes.display()))?;
    let next = paths.etc.join(".config.toml.new");
    let mut staged = Vec::new();
    let changed = stage(paths, batch, choices.as_ref(), check, &next, &mut staged).inspect_err(|_| {
        for (_, dir) in &staged {
            let _ = fs::remove_dir_all(dir);
        }
        let _ = fs::remove_file(&next);
    })?;
    if !changed {
        // Written out only for the check: config.toml stays as it is.
        let _ = fs::remove_file(&next);
    }
    commit(paths, &staged, &batch.removed, changed.then_some(next.as_path()))
        .map_err(|e| format!("couldn't put the change in place: {e}"))?;
    let mut done: Vec<String> = staged.iter().map(|(id, _)| format!("changed theme {id}")).collect();
    if changed {
        done.push("changed config.toml".into());
    }
    done.extend(batch.removed.iter().map(|id| format!("removed theme {id}")));
    Ok(done.join(", "))
}

/// Writes the themes and config beside the live ones and checks them; returns whether
/// config.toml changes.
fn stage(
    paths: &Paths,
    batch: &Batch,
    choices: Option<&Choices>,
    check: Check,
    next: &Path,
    staged: &mut Vec<(String, PathBuf)>,
) -> Res<bool> {
    for t in &batch.themes {
        let dir = paths.themes().join(format!(".{}.new", t.id));
        if dir.exists() {
            fs::remove_dir_all(&dir).map_err(at(&dir))?;
        }
        make_dir(&dir).map_err(at(&dir))?;
        staged.push((t.id.clone(), dir.clone()));
        for (name, bytes) in &t.files {
            write_file(&dir.join(name), bytes).map_err(at(&dir.join(name)))?;
        }
        let theme = Theme::load(&dir).map_err(|e| format!("{}: {e}", t.id))?;
        let held = |f: &str| valid_file(f) && t.files.iter().any(|(n, _)| n == f);
        if let Some(f) = theme.files().find(|f| !held(f)) {
            return Err(format!("{}: theme.toml names {f:?}, which isn't in the theme", t.id));
        }
    }
    let config = paths.config();
    let current = match fs::read_to_string(&config) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(at(&config)(e)),
    };
    let text = choices.map_or_else(|| Ok(current.clone()), |c| c.merge(&current))?;
    let parsed = Config::parse(&text).map_err(|e| e.to_string())?;
    for id in &batch.removed {
        if !paths.themes().join(id).join(theme::FILE).is_file() {
            return Err(format!("there's no theme {id} of yours to remove"));
        }
        if *id == parsed.theme {
            return Err(format!("{id} is the login screen's theme, so it can't be removed"));
        }
    }
    if next.exists() {
        fs::remove_file(next).map_err(at(next))?;
    }
    write_file(next, text.as_bytes()).map_err(at(next))?;
    for (id, dir) in staged.iter() {
        check(next, id, dir)?;
    }
    let theme = &parsed.theme;
    if choices.is_some() && !staged.iter().any(|(id, _)| id == theme) {
        let dir = paths
            .installed(theme)
            .ok_or_else(|| format!("there's no theme {theme} installed"))?;
        check(next, theme, &dir)?;
    }
    Ok(text != current)
}

fn at(path: &Path) -> impl Fn(io::Error) -> String + '_ {
    move |e| format!("{}: {e}", path.display())
}

/// Swaps the staged themes and config in, and the removed themes out. Only the last change is
/// kept to roll back to: its backups are set aside first and dropped once this one is in place.
/// On an error the steps taken are undone, so short of a crash between them nothing changes.
fn commit(paths: &Paths, staged: &[(String, PathBuf)], removed: &[String], config: Option<&Path>) -> io::Result<()> {
    let (mut old, mut new) = (Vec::new(), Vec::new());
    let done = set_aside(paths, &mut old).and_then(|()| put(paths, staged, removed, config, &mut new));
    if done.is_ok() {
        old.iter().for_each(|(_, to)| drop(remove(to)));
    } else {
        old.iter()
            .chain(&new)
            .rev()
            .for_each(|(from, to)| drop(fs::rename(to, from)));
    }
    sync_dir(&paths.themes());
    sync_dir(&paths.etc);
    done
}

/// Moves the last change's backups to `.old`, out of the way of this one's.
fn set_aside(paths: &Paths, moved: &mut Vec<(PathBuf, PathBuf)>) -> io::Result<()> {
    let themes = paths.themes();
    let mut old = vec![(paths.etc.join("config.toml.prev"), paths.etc.join(".config.toml.old"))];
    for (dir, id) in backups(&themes)? {
        old.push((dir, themes.join(format!(".{id}.old"))));
    }
    for (from, to) in old.into_iter().filter(|(from, _)| from.exists()) {
        let _ = remove(&to); // Left by a crash.
        mv(moved, from, to)?;
    }
    Ok(())
}

fn put(
    paths: &Paths,
    staged: &[(String, PathBuf)],
    removed: &[String],
    config: Option<&Path>,
    moved: &mut Vec<(PathBuf, PathBuf)>,
) -> io::Result<()> {
    let themes = paths.themes();
    for (id, dir) in staged {
        let live = themes.join(id);
        if live.exists() {
            mv(moved, live.clone(), themes.join(format!(".{id}.prev")))?;
        }
        mv(moved, dir.clone(), live)?;
    }
    for id in removed {
        mv(moved, themes.join(id), themes.join(format!(".{id}.prev")))?;
    }
    let Some(next) = config else { return Ok(()) };
    // Copied rather than moved, so config.toml is never missing.
    let (live, prev) = (paths.config(), paths.etc.join("config.toml.prev"));
    let copied = if live.exists() {
        fs::copy(&live, &prev).map(drop)
    } else {
        Ok(())
    };
    let done = copied.and_then(|()| fs::rename(next, &live));
    if done.is_err() {
        let _ = fs::remove_file(&prev);
    }
    done
}

fn mv(moved: &mut Vec<(PathBuf, PathBuf)>, from: PathBuf, to: PathBuf) -> io::Result<()> {
    fs::rename(&from, &to)?;
    moved.push((from, to));
    Ok(())
}

fn remove(path: &Path) -> io::Result<()> {
    if path.is_dir() {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    }
}

/// The themes the last change replaced: `.<id>.prev` folders, with their ids.
fn backups(themes: &Path) -> io::Result<Vec<(PathBuf, String)>> {
    let mut out = Vec::new();
    for entry in fs::read_dir(themes)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let id = name.strip_prefix('.').and_then(|n| n.strip_suffix(".prev"));
        if let Some(id) = id.filter(|id| valid_id(id))
            && entry.file_type()?.is_dir()
        {
            out.push((entry.path(), id.to_string()));
        }
    }
    Ok(out)
}

/// Swaps back what the last change replaced. Doing it again puts the change back.
pub fn rollback(paths: &Paths) -> Res<String> {
    let fail = |e: io::Error| format!("couldn't roll back: {e}");
    let mut undone = Vec::new();
    let prev = paths.etc.join("config.toml.prev");
    if prev.is_file() {
        swap(&paths.config(), &prev).map_err(fail)?;
        undone.push("config.toml".to_string());
    }
    let themes = paths.themes();
    if themes.is_dir() {
        for (dir, id) in backups(&themes).map_err(fail)? {
            swap(&themes.join(&id), &dir).map_err(fail)?;
            undone.push(format!("theme {id}"));
        }
    }
    sync_dir(&themes);
    sync_dir(&paths.etc);
    if undone.is_empty() {
        return Err("there's no change to roll back".into());
    }
    let undone = undone.join(", ");
    Ok(format!("rolled back {undone}; rolling back again redoes it"))
}

fn swap(live: &Path, prev: &Path) -> io::Result<()> {
    // An empty folder stands for a theme that wasn't there: renaming over it takes the theme out.
    if fs::read_dir(prev).is_ok_and(|mut d| d.next().is_none()) {
        return if live.exists() { fs::rename(live, prev) } else { Ok(()) };
    }
    let name = live.file_name().unwrap_or_default().to_string_lossy();
    let aside = live.with_file_name(format!(".{name}.swap"));
    let had = live.exists();
    if had {
        fs::rename(live, &aside)?;
    }
    fs::rename(prev, live)?;
    if had {
        fs::rename(&aside, prev)?;
    } else if live.is_dir() {
        make_dir(prev)?;
    }
    Ok(())
}

/// A file root writes for the greeter to read: new, never through a link, and world-readable.
fn write_file(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = OpenOptions::new().write(true).create_new(true).mode(0o644).open(path)?;
    file.write_all(bytes)?;
    file.set_permissions(fs::Permissions::from_mode(0o644))?;
    file.sync_all()
}

fn make_dir(path: &Path) -> io::Result<()> {
    fs::DirBuilder::new().mode(0o755).create(path)?;
    fs::set_permissions(path, fs::Permissions::from_mode(0o755))
}

fn sync_dir(path: &Path) {
    if let Ok(dir) = fs::File::open(path) {
        let _ = dir.sync_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch() -> (tempfile::TempDir, Paths) {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        fs::create_dir_all(root.join("etc/themes")).unwrap();
        fs::create_dir_all(root.join("bundled/plain")).unwrap();
        fs::write(root.join("bundled/plain/theme.toml"), "version = 1\nname = \"Plain\"\n").unwrap();
        let paths = Paths {
            etc: root.join("etc"),
            bundled: root.join("bundled"),
        };
        (tmp, paths)
    }

    fn theme(id: &str, picture: &[u8]) -> ThemeFiles {
        let toml = "# Yours.\nversion = 1\nname = \"Yours\"\n\n[[layer]]\ntype = \"image\"\nsource = \"p.png\"\n";
        ThemeFiles {
            id: id.into(),
            files: vec![("p.png".into(), picture.to_vec()), ("theme.toml".into(), toml.into())],
        }
    }

    fn pass(_: &Path, _: &str, _: &Path) -> Res<()> {
        Ok(())
    }

    fn change(config: Option<&str>, themes: Vec<ThemeFiles>) -> Batch {
        let config = config.map(String::from);
        Batch {
            config,
            themes,
            ..Default::default()
        }
    }

    #[test]
    fn names_are_plain() {
        for id in ["ducks", "my-theme", "a.b_c", "9lives"] {
            assert!(valid_id(id), "{id}");
        }
        for id in ["", ".ducks", "../etc", "a/b", "Ducks", "-x", "a b"] {
            assert!(!valid_id(id), "{id}");
        }
        for f in ["theme.toml", "grade.wgsl", "ducks.gif", "Wall-1.JPG", "font.ttf"] {
            assert!(valid_file(f), "{f}");
        }
        for f in ["x.toml", ".x.png", "../x.png", "run.sh", "x", "a b.png", "x/y.png"] {
            assert!(!valid_file(f), "{f}");
        }
    }

    #[test]
    fn a_batch_reads_back_as_written_and_nothing_else_reads() {
        let batch = change(Some("theme = \"ducks\"\n"), vec![theme("ducks", b"\x89PNG\n\0bytes")]);
        let bytes = batch.encode();
        assert_eq!(Batch::decode(&bytes).unwrap(), batch);

        let bad = |text: &[u8]| Batch::decode(text).unwrap_err();
        bad(b"lychgate-batch 2\nend\n");
        bad(b"lychgate-batch 1\nfile a.png 1\nxend\n");
        bad(b"lychgate-batch 1\ntheme ../x\nend\n");
        bad(b"lychgate-batch 1\ntheme x\nfile ../a.png 1\nxend\n");
        bad(b"lychgate-batch 1\ntheme x\nfile a.png 1\nxend\n");
        bad(b"lychgate-batch 1\nconfig 99\nshort\nend\n");
        bad(b"lychgate-batch 1\nend\nmore");
        bad(b"lychgate-batch 1\ntheme x\nfile theme.toml 99999999999\n");
        bad(b"lychgate-batch 1\nconfig 70000\n");
    }

    #[test]
    fn choices_cant_set_commands_or_odd_values() {
        assert!(Choices::parse("theme = \"ducks\"\nscale = 1.5\n[params.ducks]\nBLACK = 0.1\n").is_ok());
        for text in [
            "theme = \"ducks\"\npoweroff = [\"rm\", \"-rf\", \"/\"]\n",
            "theme = \"../x\"\n",
            "theme = \"ducks\"\nscale = 40.0\n",
            "theme = \"ducks\"\n[params.ducks]\n\"not a name\" = 1.0\n",
            "theme = \"ducks\"\n[params.ducks]\nX = nan\n",
        ] {
            assert!(Choices::parse(text).is_err(), "{text}");
        }
    }

    #[test]
    fn merging_keeps_the_files_own_words() {
        let current = "# lychgate's config\ntheme = \"plain\"\nscale = 2.0\npoweroff = [\"loginctl\", \"poweroff\"]\n\n[params.ducks]\nBLACK = 0.07 # empty space\nINK = 0.5\n\n[params.gone]\nX = 1.0\n";
        let choices = Choices::parse("theme = \"ducks\"\n[params.ducks]\nBLACK = 0.12\nWHITE = 1.2\n").unwrap();
        let merged = choices.merge(current).unwrap();
        let config = Config::parse(&merged).unwrap();
        assert_eq!(config.theme, "ducks");
        assert_eq!(config.scale, None);
        assert_eq!(config.poweroff, ["loginctl", "poweroff"]);
        assert_eq!(config.params.len(), 1);
        assert_eq!(config.params["ducks"]["BLACK"], 0.12);
        assert!(!config.params["ducks"].contains_key("INK"));
        assert!(merged.starts_with("# lychgate's config\n"), "{merged}");
        assert!(merged.contains("BLACK = 0.12 # empty space"), "{merged}");
        let first = Choices::parse("theme = \"ducks\"\nscale = 1.1\n").unwrap();
        assert_eq!(first.merge("").unwrap(), "theme = \"ducks\"\nscale = 1.1\n");
    }

    #[test]
    fn applying_installs_after_the_check_and_rolls_back() {
        let (_tmp, paths) = scratch();
        fs::write(paths.config(), "theme = \"plain\"\n").unwrap();
        let batch = change(Some("theme = \"mine\"\n"), vec![theme("mine", b"one")]);
        apply(&paths, &batch, &pass).unwrap();
        let png = paths.themes().join("mine/p.png");
        assert_eq!(fs::read(&png).unwrap(), b"one");
        assert!(fs::read_to_string(paths.config()).unwrap().contains("\"mine\""));
        assert_eq!(fs::metadata(&png).unwrap().permissions().mode() & 0o777, 0o644);

        // A new picture for it: the old theme is kept to roll back to.
        let batch = change(None, vec![theme("mine", b"two")]);
        apply(&paths, &batch, &pass).unwrap();
        assert_eq!(fs::read(&png).unwrap(), b"two");
        // The config was written out for the check only, and nothing else is left beside it.
        let mut etc: Vec<_> = fs::read_dir(&paths.etc)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        etc.sort();
        assert_eq!(etc, ["config.toml", "themes"]);
        rollback(&paths).unwrap();
        assert_eq!(fs::read(&png).unwrap(), b"one");
        rollback(&paths).unwrap();
        assert_eq!(fs::read(&png).unwrap(), b"two");
    }

    #[test]
    fn removing_sets_a_theme_aside_but_not_the_one_in_use() {
        let (_tmp, paths) = scratch();
        fs::write(paths.config(), "theme = \"plain\"\n").unwrap();
        let mine = change(Some("theme = \"mine\"\n"), vec![theme("mine", b"one")]);
        apply(&paths, &mine, &pass).unwrap();
        let remove = |config: Option<&str>, id: &str| {
            let mut batch = change(config, vec![]);
            batch.removed.push(id.into());
            assert_eq!(Batch::decode(&batch.encode()).unwrap(), batch);
            apply(&paths, &batch, &pass)
        };
        assert!(remove(None, "mine").unwrap_err().contains("login screen's theme"));
        assert!(remove(None, "plain").unwrap_err().contains("no theme plain of yours"));
        let said = remove(Some("theme = \"plain\"\n"), "mine").unwrap();
        assert_eq!(said, "changed config.toml, removed theme mine");
        assert!(!paths.themes().join("mine").exists());
        rollback(&paths).unwrap();
        assert!(paths.themes().join("mine/theme.toml").is_file());
        assert!(fs::read_to_string(paths.config()).unwrap().contains("\"mine\""));
        rollback(&paths).unwrap();
        assert!(!paths.themes().join("mine").exists());
    }

    #[test]
    fn a_change_the_login_screen_cant_load_changes_nothing() {
        let (_tmp, paths) = scratch();
        fs::write(paths.config(), "theme = \"plain\"\n").unwrap();
        let refuse = |_: &Path, id: &str, _: &Path| -> Res<()> { Err(format!("{id} is broken")) };
        let batch = change(Some("theme = \"mine\"\n"), vec![theme("mine", b"one")]);
        let e = apply(&paths, &batch, &refuse).unwrap_err();
        assert!(e.contains("mine is broken"), "{e}");
        assert_eq!(fs::read_to_string(paths.config()).unwrap(), "theme = \"plain\"\n");
        let left: Vec<_> = fs::read_dir(paths.themes()).unwrap().collect();
        assert!(left.is_empty(), "{left:?}");
        assert!(!paths.etc.join(".config.toml.new").exists());

        // A theme that names a file it doesn't hold, or a theme that isn't there.
        let mut missing = theme("mine", b"one");
        missing.files.retain(|(n, _)| n != "p.png");
        let missing = change(None, vec![missing]);
        assert!(apply(&paths, &missing, &pass).unwrap_err().contains("p.png"));
        let nowhere = change(Some("theme = \"nowhere\"\n"), vec![]);
        assert!(apply(&paths, &nowhere, &pass).unwrap_err().contains("no theme nowhere"));
        assert!(rollback(&paths).is_err());

        // A change that fails halfway in is undone, and the last change's backup is kept.
        let png = || fs::read(paths.themes().join("mine/p.png")).unwrap();
        apply(
            &paths,
            &change(None, vec![theme("mine", b"one"), theme("b", b"one")]),
            &pass,
        )
        .unwrap();
        apply(&paths, &change(None, vec![theme("mine", b"two")]), &pass).unwrap();
        fs::write(paths.themes().join(".b.prev"), "").unwrap(); // Setting b aside fails, after mine is in.
        let both = change(None, vec![theme("mine", b"three"), theme("b", b"two")]);
        let e = apply(&paths, &both, &pass).unwrap_err();
        assert!(e.contains("put the change in place"), "{e}");
        assert_eq!(png(), b"two");
        rollback(&paths).unwrap();
        assert_eq!(png(), b"one");
    }
}
