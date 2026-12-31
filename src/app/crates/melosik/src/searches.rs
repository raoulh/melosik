//! The last searches of the player: `searches.toml`, apart from the settings so that losing it
//! costs nothing else. Contract: docs/software/architecture.md, "Persistent data".

use std::path::PathBuf;

use melosik_config::store;
use melosik_core::{MAX_SEARCHES, RecentSearch, UiUpdate, Words, remember};
use serde::{Deserialize, Serialize};
use tokio::sync::{mpsc, watch};

pub const FILE: &str = "searches.toml";

/// Searches waiting for the task: each is typed or tapped, more than this is a stuck io thread.
pub const SEARCH_QUEUE: usize = 4;

/// Five entries of 256 bytes, each of which TOML may write as six.
const MAX_FILE: u64 = 16 * 1024;

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    search: Vec<Entry>,
}

#[derive(Serialize, Deserialize)]
struct Entry {
    words: String,
    day: i64,
}

/// The list and its file. What was typed is never logged, nor what the TOML reader says of the
/// file: its message may quote it.
pub struct Searches {
    path: PathBuf,
    list: Vec<RecentSearch>,
}

impl Searches {
    pub fn open(path: PathBuf) -> Self {
        let loaded = store::load_within::<Saved>(&path, MAX_FILE);
        if loaded.problem.is_some() {
            tracing::error!("{}: unreadable, the last searches are lost", path.display());
        }
        let mut list = Vec::with_capacity(MAX_SEARCHES);
        for entry in loaded.value.search.iter().rev() {
            remember(&mut list, &entry.words, entry.day);
        }
        Self { path, list }
    }
}

/// Posts the list at once and after each search. `today`: the local day number.
pub async fn run(
    searches: Searches,
    mut asked: mpsc::Receiver<Words>,
    today: impl Fn() -> i64,
    post: impl Fn(UiUpdate),
) {
    let Searches { path, mut list } = searches;
    post(UiUpdate::Searches(list.clone()));
    let (changed, to_save) = watch::channel(Vec::new());
    let listen = async move {
        while let Some(words) = asked.recv().await {
            remember(&mut list, &words, today());
            post(UiUpdate::Searches(list.clone()));
            changed.send_replace(list.clone());
        }
    };
    tokio::join!(listen, save(path, to_save));
}

/// Apart from the list, which must not wait for a disk that hangs. No delay before a write: a
/// search is typed or tapped, not repeated like a slider.
async fn save(path: PathBuf, mut changed: watch::Receiver<Vec<RecentSearch>>) {
    while changed.changed().await.is_ok() {
        let list = changed.borrow_and_update().clone();
        let saved = Saved {
            search: list
                .into_iter()
                .map(|s| Entry {
                    words: s.words.into_inner(),
                    day: s.day,
                })
                .collect(),
        };
        let to = path.clone();
        let written = tokio::task::spawn_blocking(move || store::save(&to, &saved)).await;
        if let Err(e) = written.map_err(std::io::Error::other).flatten() {
            tracing::warn!("{}: not written: {e}", path.display());
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::fs;

    use super::*;

    fn told(list: &[RecentSearch]) -> Vec<(&str, i64)> {
        list.iter().map(|s| (&*s.words, s.day)).collect()
    }

    async fn search(path: PathBuf, words: &[&str], today: i64) -> Vec<Vec<RecentSearch>> {
        let (to, asked) = mpsc::channel(8);
        for w in words {
            to.try_send((*w).into()).unwrap();
        }
        drop(to);
        let posted = RefCell::new(Vec::new());
        let post = |update| match update {
            UiUpdate::Searches(list) => posted.borrow_mut().push(list),
            other => panic!("{other:?}"),
        };
        run(Searches::open(path), asked, || today, post).await;
        posted.into_inner()
    }

    #[tokio::test]
    async fn the_last_five_are_found_again_after_a_restart() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE);
        let words = ["a", "l'été \"indien\"", "b", "c", "d", "B", "e"];
        let posted = search(path.clone(), &words, 20_000).await;
        assert_eq!(posted.len(), words.len() + 1);
        assert!(posted[0].is_empty());
        let again = search(path, &["f"], 20_001).await;
        assert_eq!(again[0], posted[words.len()]);
        assert_eq!(
            told(&again[1]),
            [
                ("f", 20_001),
                ("e", 20_000),
                ("B", 20_000),
                ("d", 20_000),
                ("c", 20_000),
            ]
        );
    }

    #[tokio::test]
    async fn the_longest_entries_fit_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE);
        let words: Vec<_> = (1..=5u8)
            .map(|i| format!("{i}{}", "\u{1}".repeat(255)))
            .collect();
        let words: Vec<_> = words.iter().map(String::as_str).collect();
        search(path.clone(), &words, 1).await;
        assert_eq!(Searches::open(path).list.len(), 5);
    }

    #[tokio::test]
    async fn a_damaged_or_too_long_file_loses_the_list_only() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE);
        let settings = dir.path().join(crate::settings::FILE);
        fs::write(&settings, "language = \"fr\"\n").unwrap();
        let one = "[[search]]\nwords = \"a\"\nday = 1\n";
        let long = one.repeat(1000);
        for damaged in ["[[search]\nwords", "search = 3\n", &long] {
            fs::write(&path, damaged).unwrap();
            assert!(Searches::open(path.clone()).list.is_empty());
            assert!(!path.exists());
        }
        fs::write(&path, one).unwrap();
        assert_eq!(told(&Searches::open(path).list), [("a", 1)]);
        assert_eq!(fs::read_to_string(settings).unwrap(), "language = \"fr\"\n");
    }

    #[tokio::test]
    async fn an_entry_that_could_not_have_been_typed_is_ignored() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE);
        let long = "x".repeat(300);
        let text = format!(
            "[[search]]\nwords = \"{long}\"\nday = 1\n[[search]]\nwords = \"a\"\nday = 1\n"
        );
        fs::write(&path, text).unwrap();
        assert_eq!(told(&Searches::open(path).list), [("a", 1)]);
    }

    #[tokio::test]
    async fn a_disk_that_refuses_keeps_the_list_on_screen() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("absent").join(FILE);
        let posted = search(path.clone(), &["a"], 3).await;
        assert_eq!(told(&posted[1]), [("a", 3)]);
        assert!(!path.exists());
    }

    #[test]
    fn refused_entries_take_no_place_among_the_five() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE);
        let long = "x".repeat(300);
        let text: String = ["a", "", "b", &long, "c", "d", "e"]
            .map(|words| format!("[[search]]\nwords = \"{words}\"\nday = 1\n"))
            .concat();
        fs::write(&path, text).unwrap();
        assert_eq!(
            told(&Searches::open(path).list),
            [("a", 1), ("b", 1), ("c", 1), ("d", 1), ("e", 1)]
        );
    }
}
