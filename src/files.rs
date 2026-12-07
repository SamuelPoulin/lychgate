//! Where themes are read from: the disk, unless an embedder without one (the web demo) bundles them.

use std::io;
use std::path::Path;
use std::sync::OnceLock;

pub type Reader = fn(&Path) -> io::Result<Vec<u8>>;

static READER: OnceLock<Reader> = OnceLock::new();

/// Reads through `reader` from now on; only the first call counts.
pub fn set_reader(reader: Reader) {
    READER.get_or_init(|| reader);
}

pub fn read(path: &Path) -> io::Result<Vec<u8>> {
    READER.get().map_or_else(|| std::fs::read(path), |reader| reader(path))
}

pub fn read_to_string(path: &Path) -> io::Result<String> {
    String::from_utf8(read(path)?).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}
