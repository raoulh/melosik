//! `confirmed.toml`, the system versions this device has confirmed. Any doubt about it, or about
//! the running version, means the version was never confirmed. Contract:
//! docs/software/architecture.md, "Watchdog and app alive".

use std::io;
use std::path::PathBuf;

use melosik_config::store;
use serde::{Deserialize, Serialize};

pub const FILE: &str = "confirmed.toml";

const MAX_FILE: u64 = 4 * 1024;

const KEPT: usize = 4;

const FORMAT: u32 = 1;

#[derive(Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    version: u32,
    /// The oldest first.
    confirmed: Vec<String>,
}

impl Default for Saved {
    fn default() -> Self {
        Self {
            version: FORMAT,
            confirmed: Vec::new(),
        }
    }
}

/// What the record says of the running system.
#[derive(Debug, PartialEq, Eq)]
pub enum Standing {
    Confirmed,
    /// The version to remember once confirmed.
    New(String),
    /// No version to read: nothing to look up, nothing to remember.
    Unknown,
}

/// The default knows no version file: every start is [`Standing::Unknown`].
#[derive(Clone, Debug, Default)]
pub struct Record {
    file: PathBuf,
    version_file: Option<PathBuf>,
}

impl Record {
    pub fn new(data_dir: &std::path::Path, version_file: Option<PathBuf>) -> Self {
        Self {
            file: data_dir.join(FILE),
            version_file,
        }
    }

    /// Blocks on the disk.
    pub fn standing(&self) -> Standing {
        let Some(version) = self.version_file.as_deref().and_then(crate::about::system) else {
            return Standing::Unknown;
        };
        match self.load() {
            Some(saved) if saved.confirmed.contains(&version) => Standing::Confirmed,
            _ => Standing::New(version),
        }
    }

    /// Blocks on the disk. A version already recorded is not written again, and the file of a
    /// newer app is left as it is.
    pub fn remember(&self, version: &str) {
        if let Err(error) = self.add(version) {
            tracing::warn!("{}: not written: {error}", self.file.display());
        }
    }

    fn add(&self, version: &str) -> io::Result<()> {
        let Some(mut saved) = self.load() else {
            return Err(io::Error::other("it belongs to a newer app"));
        };
        if saved.confirmed.iter().any(|known| known == version) {
            return Ok(());
        }
        saved.confirmed.push(version.to_owned());
        let excess = saved.confirmed.len().saturating_sub(KEPT);
        saved.confirmed.drain(..excess);
        store::save(&self.file, &saved)
    }

    /// `None` for a file this app must not interpret.
    fn load(&self) -> Option<Saved> {
        let loaded = store::load_within::<Saved>(&self.file, MAX_FILE);
        if let Some(problem) = loaded.problem {
            tracing::warn!("{problem}");
        }
        if loaded.value.version != FORMAT {
            tracing::warn!(
                "{}: its version is not {FORMAT}; kept as is, no version counts as confirmed",
                self.file.display()
            );
            return None;
        }
        Some(loaded.value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::logged;
    use std::fs;
    use std::os::unix::fs::MetadataExt;
    use tempfile::TempDir;

    fn record(dir: &TempDir, version: &str) -> Record {
        let version_file = dir.path().join("version");
        fs::write(&version_file, format!("{version}\n")).unwrap();
        Record::new(dir.path(), Some(version_file))
    }

    fn with_file(content: &str) -> (TempDir, Record) {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join(FILE), content).unwrap();
        let record = record(&dir, "1.0");
        (dir, record)
    }

    fn new(version: &str) -> Standing {
        Standing::New(version.to_owned())
    }

    fn text(dir: &TempDir) -> String {
        fs::read_to_string(dir.path().join(FILE)).unwrap()
    }

    #[test]
    fn a_remembered_version_is_confirmed_and_another_is_not() {
        let dir = tempfile::tempdir().unwrap();
        let first = record(&dir, "1.0");
        assert_eq!(first.standing(), new("1.0"));
        first.remember("1.0");
        assert_eq!(first.standing(), Standing::Confirmed);
        assert_eq!(record(&dir, "1.1").standing(), new("1.1"));
    }

    #[test]
    fn without_a_readable_version_nothing_is_confirmed() {
        let dir = tempfile::tempdir().unwrap();
        record(&dir, "1.0").remember("1.0");
        let missing = Record::new(dir.path(), Some(dir.path().join("none")));
        assert_eq!(missing.standing(), Standing::Unknown);
        assert_eq!(Record::new(dir.path(), None).standing(), Standing::Unknown);
        assert_eq!(Record::default().standing(), Standing::Unknown);
        assert_eq!(record(&dir, "").standing(), Standing::Unknown);
        assert_eq!(record(&dir, "1.0\n2.0").standing(), Standing::Unknown);
    }

    #[test]
    fn an_empty_record_confirms_nothing_and_is_filled() {
        let (dir, record) = with_file("");
        assert_eq!(record.standing(), new("1.0"));
        record.remember("1.0");
        assert_eq!(record.standing(), Standing::Confirmed);
        assert!(text(&dir).starts_with("version = 1"), "{}", text(&dir));
    }

    #[test]
    fn a_damaged_or_too_long_record_confirms_nothing_and_is_set_aside() {
        let long = format!(
            "confirmed = [\"1.0\"]\n#{}",
            "x".repeat(usize::try_from(MAX_FILE).unwrap())
        );
        for content in ["not toml [", "confirmed = \"1.0\"", long.as_str()] {
            let (dir, record) = with_file(content);
            let (standing, log) = logged(|| record.standing());
            assert_eq!(standing, new("1.0"), "{content:.40}");
            assert!(log.contains("moved to"), "{log}");
            assert!(dir.path().join("confirmed.toml.bad").exists());
            record.remember("1.0");
            assert_eq!(record.standing(), Standing::Confirmed);
        }
    }

    #[test]
    fn the_record_of_a_newer_app_confirms_nothing_and_is_kept() {
        let content = "version = 2\nconfirmed = [\"1.0\"]\n";
        let (dir, record) = with_file(content);
        assert_eq!(record.standing(), new("1.0"));
        let ((), log) = logged(|| record.remember("1.0"));
        assert!(log.contains("not written"), "{log}");
        assert_eq!(text(&dir), content);
    }

    #[test]
    fn only_the_last_four_versions_are_kept() {
        let dir = tempfile::tempdir().unwrap();
        for version in ["1", "2", "3", "4", "5", "6"] {
            record(&dir, version).remember(version);
        }
        assert_eq!(record(&dir, "2").standing(), new("2"));
        for version in ["3", "4", "5", "6"] {
            assert_eq!(record(&dir, version).standing(), Standing::Confirmed);
        }
    }

    #[test]
    fn a_longer_record_is_read_and_cut_at_the_next_write() {
        let (dir, record) = with_file("confirmed = [\"a\", \"b\", \"c\", \"d\", \"e\", \"f\"]\n");
        assert_eq!(record.standing(), new("1.0"));
        record.remember("1.0");
        let saved: Saved = toml::from_str(&text(&dir)).unwrap();
        assert_eq!(saved.confirmed, ["d", "e", "f", "1.0"]);
    }

    #[test]
    fn the_same_version_twice_is_written_once() {
        let dir = tempfile::tempdir().unwrap();
        let record = record(&dir, "1.0");
        record.remember("1.0");
        // Every write goes through a rename, which brings another inode.
        let inode = || fs::metadata(dir.path().join(FILE)).unwrap().ino();
        let _held = fs::File::open(dir.path().join(FILE)).unwrap();
        let first = inode();
        record.remember("1.0");
        assert_eq!(inode(), first);
    }

    #[test]
    fn a_power_cut_before_the_rename_leaves_the_old_record() {
        let dir = tempfile::tempdir().unwrap();
        record(&dir, "1.0").remember("1.0");
        fs::write(dir.path().join("confirmed.toml.tmp"), "version = 1\nconf").unwrap();
        assert_eq!(record(&dir, "1.0").standing(), Standing::Confirmed);
        assert_eq!(record(&dir, "1.1").standing(), new("1.1"));
    }

    #[test]
    fn a_record_that_cannot_be_written_is_only_logged() {
        let dir = tempfile::tempdir().unwrap();
        let version_file = dir.path().join("version");
        fs::write(&version_file, "1.0\n").unwrap();
        let record = Record::new(&dir.path().join("none"), Some(version_file));
        let ((), log) = logged(|| record.remember("1.0"));
        assert!(log.contains("WARN") && log.contains("not written"), "{log}");
        assert_eq!(record.standing(), new("1.0"));
    }
}
