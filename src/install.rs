//! Changing the login screen as root: what `lychgate-helper` does once polkit has had an
//! administrator's password.
//!
//! The settings window runs as you and can't write /etc. It hands the helper a [`Batch`] on
//! stdin: config.toml's new choices and themes to add, replace or remove. Nothing in it is trusted.
//! Names must match strict patterns, sizes are capped, files only ever go into /etc/lychgate, and
//! F1 and F2's commands can't be set at all. Before anything takes effect, the login screen's own
//! user runs `lychgate check` on the result, so a theme it couldn't read or load never goes live;
//! the pictures and shaders are only ever decoded as that user, never as root. A change is staged in
//! `.next` and traded with what's live; what it replaced is then in `.previous`, and `lychgate
//! rollback` trades it back.

use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use rustix::fs::{CWD, RenameFlags, renameat_with};
use serde::{Deserialize, Serialize};

use crate::config::{Config, Params};
use crate::theme::{self, Theme};

type Res<T> = std::result::Result<T, String>;

/// What a batch starts with: a window still open from before an update may send an older kind.
const MAGIC: &[u8] = b"lychgate-batch 2\n";
/// The most a batch may hold: a few themes with a large GIF each.
pub const MAX_BATCH: usize = 96 << 20;
const MAX_CONFIG: usize = 64 << 10;
const MAX_THEMES: usize = 8;
const MAX_FILES: usize = 32;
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

#[derive(Debug, Default, Deserialize, PartialEq, Serialize)]
pub struct Batch {
    /// config.toml's new choices, as [`Choices`] reads them.
    pub config: Option<String>,
    /// Themes to put in /etc/lychgate/themes, each replacing any of the same name.
    pub themes: Vec<ThemeFiles>,
    /// A theme to take out of /etc/lychgate/themes, by name.
    pub removed: Option<String>,
}

/// A theme as a batch carries it: its folder's name and its files.
#[derive(Debug, Deserialize, PartialEq, Serialize)]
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
    /// The batch as the helper reads it on stdin.
    pub fn encode(&self) -> Vec<u8> {
        postcard::to_extend(self, MAGIC.to_vec()).expect("a batch is plain data")
    }

    /// Reads a batch, refusing names that aren't plain and sizes out of bounds.
    pub fn decode(bytes: &[u8]) -> Res<Batch> {
        if bytes.len() > MAX_BATCH {
            return Err(format!("the change is over {} MB", MAX_BATCH >> 20));
        }
        let body = bytes
            .strip_prefix(MAGIC)
            .ok_or("that isn't a batch from this version's settings window")?;
        let (batch, rest): (Batch, _) =
            postcard::take_from_bytes(body).map_err(|e| format!("the batch doesn't read: {e}"))?;
        if !rest.is_empty() {
            return Err("the batch goes on after its end".into());
        }
        if batch.config.as_ref().is_some_and(|c| c.len() > MAX_CONFIG) {
            return Err(format!("the config is over {} KB", MAX_CONFIG >> 10));
        }
        if batch.themes.len() > MAX_THEMES {
            return Err(format!("more than {MAX_THEMES} themes"));
        }
        if let Some(id) = batch
            .themes
            .iter()
            .map(|t| &t.id)
            .chain(&batch.removed)
            .find(|id| !valid_id(id))
        {
            return Err(format!("{id:?} isn't a theme name"));
        }
        for t in &batch.themes {
            if t.files.len() > MAX_FILES {
                return Err(format!("{}: more than {MAX_FILES} files", t.id));
            }
            if let Some((name, _)) = t.files.iter().find(|(name, _)| !valid_file(name)) {
                return Err(format!("{name:?} isn't a file a theme can hold"));
            }
        }
        Ok(batch)
    }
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

    /// What the last change replaced, laid out as `etc` is.
    fn previous(&self) -> PathBuf {
        self.etc.join(".previous")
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

/// Makes a batch's change, once the login screen's user has loaded the result, keeping what it
/// replaces to roll back to. On any failure nothing has changed, short of a crash while it goes in.
pub fn apply(paths: &Paths, batch: &Batch, check: Check) -> Res<String> {
    let next = paths.etc.join(".next");
    let changed = stage(paths, batch, check, &next).inspect_err(|_| {
        let _ = fs::remove_dir_all(&next);
    })?;
    commit(paths, &next).map_err(|e| format!("couldn't put the change in place: {e}"))?;
    let mut done: Vec<String> = batch.themes.iter().map(|t| format!("changed theme {}", t.id)).collect();
    if changed {
        done.push("changed config.toml".into());
    }
    done.extend(batch.removed.iter().map(|id| format!("removed theme {id}")));
    Ok(done.join(", "))
}

/// Lays the change out in `next` as `etc` is, an empty folder standing for a theme to remove, and
/// checks it; returns whether config.toml changes.
fn stage(paths: &Paths, batch: &Batch, check: Check, next: &Path) -> Res<bool> {
    let choices = batch.config.as_deref().map(Choices::parse).transpose()?;
    if choices.is_none() && batch.themes.is_empty() && batch.removed.is_none() {
        return Err("there's nothing to change".into());
    }
    let (live, themes) = (paths.themes(), next.join("themes"));
    let made = fs::DirBuilder::new().recursive(true).mode(0o755).create(&live);
    made.map_err(at(&live))?;
    if next.exists() {
        fs::remove_dir_all(next).map_err(at(next))?; // Left by a crash.
    }
    make_dir(next).and_then(|()| make_dir(&themes)).map_err(at(next))?;
    for t in &batch.themes {
        let dir = themes.join(&t.id);
        make_dir(&dir).map_err(at(&dir))?;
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
    let text = choices
        .as_ref()
        .map_or_else(|| Ok(current.clone()), |c| c.merge(&current))?;
    let theme = Config::parse(&text).map_err(|e| e.to_string())?.theme;
    if let Some(id) = &batch.removed {
        if !live.join(id).join(theme::FILE).is_file() {
            return Err(format!("there's no theme {id} of yours to remove"));
        }
        if *id == theme {
            return Err(format!("{id} is the login screen's theme, so it can't be removed"));
        }
        make_dir(&themes.join(id)).map_err(at(&themes.join(id)))?;
    }
    let config = next.join("config.toml");
    write_file(&config, text.as_bytes()).map_err(at(&config))?;
    for t in &batch.themes {
        check(&config, &t.id, &themes.join(&t.id))?;
    }
    if choices.is_some() && !batch.themes.iter().any(|t| t.id == theme) {
        let dir = paths
            .installed(&theme)
            .ok_or_else(|| format!("there's no theme {theme} installed"))?;
        check(&config, &theme, &dir)?;
    }
    let changed = text != current;
    if !changed {
        // Written out only for the check: config.toml stays as it is.
        fs::remove_file(&config).map_err(at(&config))?;
    }
    Ok(changed)
}

fn at(path: &Path) -> impl Fn(io::Error) -> String + '_ {
    move |e| format!("{}: {e}", path.display())
}

/// Puts `next` in place, and what it replaced in `.previous`. Only the last change is kept.
fn commit(paths: &Paths, next: &Path) -> io::Result<()> {
    trade_all(paths, next)?;
    trade(&paths.previous(), next).inspect_err(|_| {
        let _ = trade_all(paths, next);
    })?;
    let _ = fs::remove_dir_all(next); // The change before, now.
    sync_dir(&paths.etc);
    Ok(())
}

/// Puts back what the last change replaced. Doing it again puts the change back.
pub fn rollback(paths: &Paths) -> Res<String> {
    let previous = paths.previous();
    if !previous.is_dir() {
        return Err("there's no change to roll back".into());
    }
    let undone = trade_all(paths, &previous).map_err(|e| format!("couldn't roll back: {e}"))?;
    let undone = undone.join(", ");
    Ok(format!("rolled back {undone}; rolling back again redoes it"))
}

/// Trades the themes and config.toml in `with` for the live ones, all or, on an error, none.
/// Returns what they are.
fn trade_all(paths: &Paths, with: &Path) -> io::Result<Vec<String>> {
    let mut items = Vec::new();
    for entry in fs::read_dir(with.join("themes"))? {
        let id = entry?.file_name();
        items.push((format!("theme {}", id.display()), Path::new("themes").join(id)));
    }
    items.sort();
    if with.join("config.toml").exists() {
        items.push(("config.toml".into(), "config.toml".into()));
    }
    for (i, (_, item)) in items.iter().enumerate() {
        trade(&paths.etc.join(item), &with.join(item)).inspect_err(|_| {
            for (_, item) in items[..i].iter().rev() {
                let _ = trade(&paths.etc.join(item), &with.join(item));
            }
        })?;
    }
    sync_dir(&paths.themes());
    sync_dir(&paths.etc);
    Ok(items.into_iter().map(|(what, _)| what).collect())
}

/// Trades `live` and `other` in one step. An empty folder in `other` stands for nothing in `live`.
fn trade(live: &Path, other: &Path) -> io::Result<()> {
    if !live.exists() {
        make_dir(live)?;
    }
    let done = renameat_with(CWD, live, CWD, other, RenameFlags::EXCHANGE);
    let _ = fs::remove_dir(live); // Only goes if it's empty.
    Ok(done?)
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

        let bad = |bytes: &[u8]| Batch::decode(bytes).unwrap_err();
        bad(b"lychgate-batch 1\nend\n");
        bad(&bytes[..bytes.len() - 1]);
        bad(&[&bytes[..], b"more"].concat());
        let refused = |batch: Batch| bad(&batch.encode());
        refused(change(Some(&"#".repeat(MAX_CONFIG + 1)), vec![]));
        refused(change(None, vec![theme("../x", b"")]));
        refused(change(
            None,
            (0..=MAX_THEMES).map(|i| theme(&format!("t{i}"), b"")).collect(),
        ));
        let holding = |names: Vec<String>| {
            let files = names.into_iter().map(|n| (n, vec![])).collect();
            change(None, vec![ThemeFiles { id: "x".into(), files }])
        };
        refused(holding(vec!["../a.png".into()]));
        refused(holding((0..=MAX_FILES).map(|i| format!("{i}.png")).collect()));
        let removed = Some("../x".into());
        refused(Batch {
            removed,
            ..Default::default()
        });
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
        assert_eq!(etc, [".previous", "config.toml", "themes"]);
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
            batch.removed = Some(id.into());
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
        assert!(!paths.etc.join(".next").exists());

        // A theme that names a file it doesn't hold, or a theme that isn't there.
        let mut missing = theme("mine", b"one");
        missing.files.retain(|(n, _)| n != "p.png");
        let missing = change(None, vec![missing]);
        assert!(apply(&paths, &missing, &pass).unwrap_err().contains("p.png"));
        let nowhere = change(Some("theme = \"nowhere\"\n"), vec![]);
        assert!(apply(&paths, &nowhere, &pass).unwrap_err().contains("no theme nowhere"));
        // The same theme or file twice.
        let twice = change(None, vec![theme("mine", b"one"), theme("mine", b"two")]);
        assert!(apply(&paths, &twice, &pass).is_err());
        let mut twice = theme("mine", b"one");
        twice.files.push(("p.png".into(), vec![]));
        assert!(apply(&paths, &change(None, vec![twice]), &pass).is_err());
        assert!(!paths.themes().join("mine").exists());
        assert!(rollback(&paths).is_err());
    }

    #[test]
    fn a_theme_added_goes_when_rolled_back() {
        let (_tmp, paths) = scratch();
        apply(&paths, &change(None, vec![theme("mine", b"one")]), &pass).unwrap();
        rollback(&paths).unwrap();
        assert!(!paths.themes().join("mine").exists());
        rollback(&paths).unwrap();
        assert!(paths.themes().join("mine/p.png").is_file());

        // The first config.toml, too.
        apply(&paths, &change(Some("theme = \"mine\"\n"), vec![]), &pass).unwrap();
        rollback(&paths).unwrap();
        assert!(!paths.config().exists());
    }

    #[test]
    fn a_change_or_rollback_that_fails_halfway_is_undone() {
        let (_tmp, paths) = scratch();
        fs::write(paths.config(), "theme = \"plain\"\n").unwrap();
        let png = || fs::read(paths.themes().join("mine/p.png")).unwrap();
        let config = || fs::read_to_string(paths.config()).unwrap();
        let both = |config: Option<&str>, picture| change(config, vec![theme("mine", picture), theme("z", picture)]);
        apply(&paths, &both(None, b"one"), &pass).unwrap();
        apply(&paths, &both(Some("theme = \"mine\"\n"), b"two"), &pass).unwrap();

        // Trading z, a link to nowhere, fails after mine is traded.
        let (z, kept) = (paths.themes().join("z"), paths.etc.join("z"));
        fs::rename(&z, &kept).unwrap();
        std::os::unix::fs::symlink("nowhere", &z).unwrap();
        let e = apply(&paths, &both(None, b"three"), &pass).unwrap_err();
        assert!(e.contains("put the change in place"), "{e}");
        assert_eq!(png(), b"two");
        rollback(&paths).unwrap_err();
        assert_eq!(png(), b"two");
        assert!(config().contains("\"mine\""));

        // The last change's backup is still there.
        fs::remove_file(&z).unwrap();
        fs::rename(&kept, &z).unwrap();
        rollback(&paths).unwrap();
        assert_eq!(png(), b"one");
        assert!(config().contains("\"plain\""));
    }
}
