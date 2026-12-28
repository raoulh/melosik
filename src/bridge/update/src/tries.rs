//! How many times a version was tried, kept across the starts of the board.

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

pub const MAX: u32 = 3;

pub struct Tries {
    path: PathBuf,
    /// There when the data partition is not: what is written in its place is lost.
    lost: PathBuf,
}

impl Tries {
    pub fn new(path: impl Into<PathBuf>, lost: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            lost: lost.into(),
        }
    }

    /// Unreadable or about another version: none.
    pub fn count(&self, version: &str) -> u32 {
        let text = fs::read_to_string(&self.path).unwrap_or_default();
        match text.trim_end().split_once(' ') {
            Some((count, of)) if of == version => count.parse().unwrap_or(0),
            _ => 0,
        }
    }

    /// On the disk before it returns: a cut during the try it announces must find it counted.
    pub fn record(&self, version: &str, count: u32) -> io::Result<()> {
        if self.lost.exists() {
            return Err(io::Error::other("no data partition"));
        }
        let dir = self.path.parent().unwrap_or(Path::new("."));
        let new = self.path.with_extension("new");
        let mut file = File::create(&new)?;
        writeln!(file, "{count} {version}")?;
        file.sync_all()?;
        fs::rename(&new, &self.path)?;
        File::open(dir)?.sync_all()
    }

    pub fn clear(&self) {
        let _ = fs::remove_file(&self.path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::TempDir;

    #[test]
    fn counts_per_version_until_cleared() {
        let dir = TempDir::new("tries");
        let tries = Tries::new(dir.path().join("bridge-tries"), dir.path().join("lost"));
        assert_eq!(tries.count("a"), 0);
        tries.record("a", 2).unwrap();
        assert_eq!((tries.count("a"), tries.count("b")), (2, 0));
        tries.record("b", 1).unwrap();
        assert_eq!((tries.count("a"), tries.count("b")), (0, 1));
        tries.clear();
        assert_eq!(tries.count("b"), 0);
        tries.clear();
    }

    #[test]
    fn a_damaged_file_counts_for_none() {
        let dir = TempDir::new("tries-damaged");
        let tries = Tries::new(dir.path().join("bridge-tries"), dir.path().join("lost"));
        for text in ["", "a", "x a", "-1 a"] {
            fs::write(dir.path().join("bridge-tries"), text).unwrap();
            assert_eq!(tries.count("a"), 0, "{text:?}");
        }
    }

    #[test]
    fn a_count_that_cannot_be_written_is_an_error() {
        let tries = Tries::new("/nonexistent/tries", "/nonexistent/lost");
        assert!(tries.record("a", 1).is_err());
    }

    #[test]
    fn nothing_is_counted_without_the_data_partition() {
        let dir = TempDir::new("tries-lost");
        let path = dir.path().join("bridge-tries");
        fs::write(dir.path().join("lost"), "").unwrap();
        let tries = Tries::new(&path, dir.path().join("lost"));
        let error = tries.record("a", 1).unwrap_err().to_string();
        assert_eq!(error, "no data partition");
        assert!(!path.exists());
    }
}
