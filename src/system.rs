//! What the machine offers: desktop sessions, its name, and the last choice made.

#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
#[cfg(unix)]
use std::path::Path;
use std::path::PathBuf;

#[cfg(unix)]
use freedesktop_desktop_entry::DesktopEntry;

/// The last choice, kept by the installed greeter (the `greeter` user has no home).
const LAST: &str = "/var/cache/lychgate/last";

#[derive(Clone, Debug, PartialEq)]
pub struct Session {
    /// The `.desktop` file's name without its extension, e.g. `gnome`.
    pub id: String,
    pub name: String,
    pub exec: String,
    /// `DesktopNames`, for `XDG_CURRENT_DESKTOP`.
    pub desktops: String,
}

impl Session {
    #[cfg(unix)]
    pub fn from_entry(entry: &DesktopEntry) -> Option<Session> {
        if entry.no_display() || entry.hidden() || entry.try_exec().is_some_and(|p| !installed(p)) {
            return None;
        }
        Some(Session {
            id: entry.appid.clone(),
            name: entry.name(&[] as &[&str])?.into_owned(),
            exec: entry.exec()?.to_string(),
            desktops: entry
                .desktop_entry("DesktopNames")
                .unwrap_or_default()
                .trim_end_matches(';')
                .replace(';', ":"),
        })
    }

    /// Runs `Exec`, keeping its output in `~/.local/state/lychgate-session.log`, as greetd
    /// discards it. greetd joins these with spaces into a shell command, so the script is quoted.
    pub fn cmd(&self) -> Result<Vec<String>, shlex::QuoteError> {
        let script = format!(
            "mkdir -p \"$HOME/.local/state\"; exec {} >\"$HOME/.local/state/lychgate-session.log\" 2>&1",
            self.exec
        );
        Ok(vec![
            "/bin/sh".into(),
            "-c".into(),
            shlex::try_quote(&script)?.into_owned(),
        ])
    }

    pub fn env(&self) -> Vec<String> {
        let mut env = vec![
            "XDG_SESSION_TYPE=wayland".into(),
            format!("XDG_SESSION_DESKTOP={}", self.id),
        ];
        if !self.desktops.is_empty() {
            env.push(format!("XDG_CURRENT_DESKTOP={}", self.desktops));
        }
        env
    }
}

/// Whether `program` (a path, else a name on `PATH` or NixOS's) is an executable file.
#[cfg(unix)]
fn installed(program: &str) -> bool {
    let runs = |p: &Path| {
        p.metadata()
            .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
    };
    if program.contains('/') {
        return runs(Path::new(program));
    }
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path)
        .chain([PathBuf::from("/run/current-system/sw/bin")])
        .any(|dir| runs(&dir.join(program)))
}

/// Where `wayland-sessions` folders are: `$XDG_DATA_DIRS`, then NixOS's.
pub fn session_dirs() -> Vec<PathBuf> {
    let data = std::env::var_os("XDG_DATA_DIRS")
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    std::env::split_paths(&data)
        .chain([PathBuf::from("/run/current-system/sw/share")])
        .map(|dir| dir.join("wayland-sessions"))
        .collect()
}

/// Sessions in `dirs`, the first of each id winning, sorted by name.
#[cfg(unix)]
pub fn sessions_in(dirs: &[PathBuf]) -> Vec<Session> {
    let mut out: Vec<Session> = Vec::new();
    for dir in dirs {
        let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .collect();
        files.retain(|p| p.extension().is_some_and(|e| e == "desktop"));
        files.sort();
        for path in files {
            let Ok(entry) = DesktopEntry::from_path(&path, None::<&[&str]>) else {
                continue;
            };
            if let Some(session) = Session::from_entry(&entry)
                && !out.iter().any(|o| o.id == session.id)
            {
                out.push(session);
            }
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

#[cfg(unix)]
pub fn sessions() -> Vec<Session> {
    sessions_in(&session_dirs())
}

pub fn hostname() -> String {
    std::fs::read_to_string("/etc/hostname")
        .map(|h| h.trim().to_string())
        .unwrap_or_default()
}

/// The user and session picked at the last successful login.
#[derive(Default, Debug, PartialEq)]
pub struct Last {
    pub user: Option<String>,
    pub session: Option<String>,
}

impl Last {
    pub fn load() -> Last {
        std::fs::read_to_string(LAST).map_or_else(|_| Last::default(), |text| Last::parse(&text))
    }

    pub fn parse(text: &str) -> Last {
        let mut lines = text
            .lines()
            .map(str::trim)
            .map(|l| (!l.is_empty()).then(|| l.to_string()));
        Last {
            user: lines.next().flatten(),
            session: lines.next().flatten(),
        }
    }

    pub fn save(user: &str, session: &str) -> std::io::Result<()> {
        std::fs::write(LAST, format!("{user}\n{session}\n"))
    }
}
