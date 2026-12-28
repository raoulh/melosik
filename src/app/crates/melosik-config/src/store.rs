//! State files of the data directory (settings, alarms, identity), written so that a power cut
//! leaves either the old file or the new one.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde::de::DeserializeOwned;

/// A state file as read at start.
#[derive(Debug, PartialEq)]
pub struct Loaded<T> {
    pub value: T,
    /// Why the defaults were used instead of the file; the caller logs it at ERROR, as settings
    /// or alarms were lost.
    pub problem: Option<String>,
}

/// Missing file: defaults. Unreadable or unparsable file: defaults, and the file is kept aside
/// as `<name>.bad` so that the next save does not erase what a human may want to look at.
pub fn load<T: DeserializeOwned + Default>(path: &Path) -> Loaded<T> {
    load_within(path, u64::MAX)
}

/// As [`load`], for a file whose size is known to be bounded: one longer than `max` bytes is
/// damaged, and is not read into memory.
pub fn load_within<T: DeserializeOwned + Default>(path: &Path, max: u64) -> Loaded<T> {
    // A leftover from a save cut short: the real file is still the old one.
    let _ = fs::remove_file(tmp_path(path));
    let text = match read(path, max) {
        Ok(Some(text)) => text,
        Ok(None) => return set_aside(path, format!("longer than {max} bytes")),
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            return Loaded {
                value: T::default(),
                problem: None,
            };
        }
        Err(e) => return set_aside(path, format!("cannot read: {e}")),
    };
    match toml::from_str(&text) {
        Ok(value) => Loaded {
            value,
            problem: None,
        },
        Err(e) => set_aside(path, format!("cannot parse: {}", e.message())),
    }
}

fn read(path: &Path, max: u64) -> io::Result<Option<String>> {
    let mut text = String::new();
    let file = File::open(path)?;
    if file.metadata()?.len() > max {
        return Ok(None);
    }
    file.take(max).read_to_string(&mut text)?;
    Ok(Some(text))
}

fn set_aside<T: Default>(path: &Path, why: String) -> Loaded<T> {
    let bad = with_suffix(path, ".bad");
    let problem = match fs::rename(path, &bad) {
        Ok(()) => format!(
            "{}: {why}; moved to {}, defaults used",
            path.display(),
            bad.display()
        ),
        Err(e) => format!(
            "{}: {why}; defaults used (cannot move it aside: {e})",
            path.display()
        ),
    };
    Loaded {
        value: T::default(),
        problem: Some(problem),
    }
}

pub fn save<T: Serialize>(path: &Path, value: &T) -> io::Result<()> {
    let text = toml::to_string(value).map_err(io::Error::other)?;
    write_atomic(path, text.as_bytes(), &mut |_| Ok(()))
}

/// For a file that something else than the app reads: `text` as is.
pub fn save_text(path: &Path, text: &str) -> io::Result<()> {
    write_atomic(path, text.as_bytes(), &mut |_| Ok(()))
}

/// The points where a power cut is simulated by the tests.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Step {
    Created,
    Written,
    Synced,
    Renamed,
}

/// Temporary file in the same directory (rename is atomic only within a file system), synced
/// before the rename, and the directory synced after it so that the rename itself is durable.
pub(crate) fn write_atomic(
    path: &Path,
    bytes: &[u8],
    cut: &mut dyn FnMut(Step) -> io::Result<()>,
) -> io::Result<()> {
    let tmp = tmp_path(path);
    let dir = path
        .parent()
        .filter(|d| !d.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut f = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(&tmp)?;
    cut(Step::Created)?;
    f.write_all(bytes)?;
    cut(Step::Written)?;
    f.sync_all()?;
    cut(Step::Synced)?;
    fs::rename(&tmp, path)?;
    cut(Step::Renamed)?;
    File::open(dir)?.sync_all()
}

fn tmp_path(path: &Path) -> PathBuf {
    with_suffix(path, ".tmp")
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut s = path.as_os_str().to_owned();
    s.push(suffix);
    s.into()
}

#[cfg(test)]
mod tests {
    use serde::Deserialize;

    use super::*;

    #[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
    struct Settings {
        volume: u8,
        name: String,
    }

    fn old() -> Settings {
        Settings {
            volume: 10,
            name: "old".into(),
        }
    }

    fn new() -> Settings {
        Settings {
            volume: 90,
            name: "new".repeat(1000),
        }
    }

    #[test]
    fn save_then_load_round_trips() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.toml");
        save(&path, &new()).unwrap();
        assert_eq!(
            load::<Settings>(&path),
            Loaded {
                value: new(),
                problem: None
            }
        );
        assert!(!tmp_path(&path).exists());
    }

    /// A reader that opened the old file keeps the whole old content: the rename gives the new
    /// one a new inode, where a write in place would truncate the file under the reader.
    #[test]
    fn save_then_load_round_trips_through_a_replaced_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.toml");
        save(&path, &old()).unwrap();
        let before = fs::read_to_string(&path).unwrap();
        let mut reader = File::open(&path).unwrap();
        save(&path, &new()).unwrap();
        assert!(!tmp_path(&path).exists());
        let mut seen = String::new();
        reader.read_to_string(&mut seen).unwrap();
        assert_eq!(seen, before);
        assert_eq!(load::<Settings>(&path).value, new());
    }

    #[test]
    fn a_file_longer_than_its_bound_is_set_aside() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.toml");
        save(&path, &new()).unwrap();
        let size = fs::metadata(&path).unwrap().len();
        assert_eq!(load_within::<Settings>(&path, size).value, new());
        let loaded = load_within::<Settings>(&path, size - 1);
        assert_eq!(loaded.value, Settings::default());
        assert!(loaded.problem.unwrap().contains("longer than"));
        assert!(with_suffix(&path, ".bad").exists());
    }

    #[test]
    fn a_missing_file_gives_the_defaults_silently() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(
            load::<Settings>(&dir.path().join("none.toml")),
            Loaded {
                value: Settings::default(),
                problem: None
            }
        );
    }

    #[test]
    fn a_power_cut_during_the_write_leaves_the_old_or_the_new_file() {
        for cut_at in [Step::Created, Step::Written, Step::Synced, Step::Renamed] {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("settings.toml");
            save(&path, &old()).unwrap();
            let bytes = toml::to_string(&new()).unwrap();
            let result = write_atomic(&path, bytes.as_bytes(), &mut |step| {
                if step == cut_at {
                    Err(io::Error::other("power cut"))
                } else {
                    Ok(())
                }
            });
            assert!(result.is_err());
            let loaded = load::<Settings>(&path);
            assert_eq!(loaded.problem, None, "cut at {cut_at:?}");
            let expected = if cut_at == Step::Renamed {
                new()
            } else {
                old()
            };
            assert_eq!(loaded.value, expected, "cut at {cut_at:?}");
            assert!(
                !tmp_path(&path).exists(),
                "cut at {cut_at:?}: the leftover is cleaned at load"
            );
        }
    }

    #[test]
    fn a_stale_temporary_file_is_overwritten_not_appended() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.toml");
        fs::write(tmp_path(&path), "garbage ".repeat(500)).unwrap();
        save(&path, &new()).unwrap();
        let loaded = load::<Settings>(&path);
        assert_eq!(loaded.problem, None);
        assert_eq!(loaded.value, new());
    }

    #[test]
    fn a_truncated_temporary_file_never_replaces_the_old_one() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.toml");
        save(&path, &old()).unwrap();
        fs::write(tmp_path(&path), "volume = 9").unwrap();
        assert_eq!(load::<Settings>(&path).value, old());
    }

    #[test]
    fn a_corrupt_file_is_set_aside_and_the_defaults_used() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.toml");
        fs::write(&path, "volume = \"loud\"").unwrap();
        let loaded = load::<Settings>(&path);
        assert_eq!(loaded.value, Settings::default());
        assert!(loaded.problem.unwrap().contains("cannot parse"));
        assert_eq!(
            fs::read_to_string(with_suffix(&path, ".bad")).unwrap(),
            "volume = \"loud\""
        );
        assert!(!path.exists());
    }

    #[test]
    fn an_unreadable_file_gives_the_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.toml");
        fs::create_dir(&path).unwrap();
        let loaded = load::<Settings>(&path);
        assert_eq!(loaded.value, Settings::default());
        assert!(loaded.problem.unwrap().contains("cannot read"));
    }

    #[test]
    fn a_file_that_cannot_be_set_aside_still_gives_the_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.toml");
        fs::write(&path, "volume = \"loud\"").unwrap();
        fs::create_dir(with_suffix(&path, ".bad")).unwrap();
        fs::write(with_suffix(&path, ".bad").join("x"), "").unwrap();
        let loaded = load::<Settings>(&path);
        assert!(loaded.problem.unwrap().contains("cannot move it aside"));
    }

    #[test]
    fn save_fails_cleanly_when_the_directory_is_missing() {
        let dir = tempfile::tempdir().unwrap();
        assert!(save(&dir.path().join("no/settings.toml"), &old()).is_err());
    }

    #[test]
    fn side_files_sit_next_to_the_file() {
        assert_eq!(tmp_path(Path::new("s.toml")), PathBuf::from("s.toml.tmp"));
        assert_eq!(
            with_suffix(Path::new("/d/s.toml"), ".bad"),
            PathBuf::from("/d/s.toml.bad")
        );
    }

    #[test]
    fn a_bare_file_name_is_written_in_the_current_directory() {
        struct Cleanup(PathBuf);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = fs::remove_file(&self.0);
                let _ = fs::remove_file(tmp_path(&self.0));
            }
        }
        let name = PathBuf::from(format!("store-test-bare-{}.toml", std::process::id()));
        let _cleanup = Cleanup(name.clone());
        save(&name, &new()).unwrap();
        assert_eq!(load::<Settings>(&name).value, new());
        assert!(!tmp_path(&name).exists());
    }
}
