//! The rail's stills: each theme's login screen, drawn once and cached, and its picture.

use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::Path;
use std::process::Command;

use super::{Entry, cache_dir};
use crate::assets::upright;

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
pub fn fill<'a>(themes: impl IntoIterator<Item = &'a Entry>) {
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

#[cfg(test)]
mod tests {
    use super::*;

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
