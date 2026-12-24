//! Player identity kept across launches, so that LMS sees the same player after a restart.

use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use melosik_config::store;
use melosik_core::{Mac, PlayerIdentity};
use serde::{Deserialize, Serialize};
use tokio::sync::watch;

use crate::settings::RETRY_DELAY;

pub const FILE: &str = "identity.toml";

/// Last resort when neither the config nor the host gives a name.
pub const FALLBACK_NAME: &str = "Melosik";

/// What `identity.toml` holds. The name is only the one set from LMS.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Stored {
    pub mac: Option<String>,
    pub name: Option<String>,
}

/// Identity inputs other than the stored file, highest precedence first within each field.
#[derive(Debug, Default, Clone)]
pub struct Sources {
    pub config_mac: Option<String>,
    pub cli_name: Option<String>,
    pub config_name: Option<String>,
    pub hostname: Option<String>,
}

impl Sources {
    /// Whether the command line sets the name, over any rename.
    pub fn name_is_fixed(&self) -> bool {
        self.cli_name
            .as_deref()
            .is_some_and(|n| !n.trim().is_empty())
    }
}

/// MAC: config > stored > drawn. Name: command line > set from LMS > config > host name.
/// Returns whether `stored` changed and must be saved.
pub fn resolve(
    stored: &mut Stored,
    sources: &Sources,
    draw: impl FnOnce() -> Mac,
) -> (PlayerIdentity, bool) {
    let mut dirty = false;
    let configured = sources.config_mac.as_deref().and_then(|m| m.parse().ok());
    let kept = stored.mac.as_deref().map(str::parse::<Mac>);
    let mac = match (configured, kept) {
        (Some(mac), _) => mac,
        (None, Some(Ok(mac))) => mac,
        (None, kept) => {
            if kept.is_some() {
                tracing::error!(
                    "{FILE}: {:?} is not a MAC address, a new one is drawn",
                    stored.mac
                );
            }
            let mac = draw();
            stored.mac = Some(mac.to_string());
            dirty = true;
            mac
        }
    };
    let name = [
        &sources.cli_name,
        &stored.name,
        &sources.config_name,
        &sources.hostname,
    ]
    .into_iter()
    .flatten()
    .find(|name| !name.trim().is_empty())
    .cloned()
    .unwrap_or_else(|| FALLBACK_NAME.into());
    (PlayerIdentity { mac, name }, dirty)
}

/// Reads, completes and saves the identity. A corrupt file is replaced, never fatal: the player
/// then shows up in LMS as a new one, which the ERROR line explains.
pub fn load(data_dir: &Path, sources: &Sources) -> (PlayerIdentity, Stored) {
    let path = data_dir.join(FILE);
    let loaded = store::load::<Stored>(&path);
    if let Some(problem) = &loaded.problem {
        tracing::error!("{problem}");
    }
    let mut stored = loaded.value;
    let (identity, dirty) = resolve(&mut stored, sources, random_mac);
    if (dirty || loaded.problem.is_some())
        && let Err(e) = save(data_dir, &stored)
    {
        let consequence = if dirty {
            "; identity not persistent, LMS will see a new player at each start"
        } else {
            ""
        };
        tracing::error!("{}: not saved: {e}{consequence}", path.display());
    }
    (identity, stored)
}

pub fn save(data_dir: &Path, stored: &Stored) -> io::Result<()> {
    std::fs::create_dir_all(data_dir)?;
    store::save(&data_dir.join(FILE), stored)
}

/// A locally administered unicast address, so that it cannot clash with a vendor's.
pub fn random_mac() -> Mac {
    let mut hasher = RandomState::new().build_hasher();
    let now = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default();
    hasher.write_u128(now.as_nanos());
    let [a, b, c, d, e, f, ..] = hasher.finish().to_le_bytes();
    Mac([(a & 0xfc) | 0x02, b, c, d, e, f])
}

/// Saves every new name, from LMS or from the screen, so that it survives a restart. `asked`
/// is heard apart from `names`: the player takes a rename only once it has looked up and
/// reached the server. `lost` holds while the disk refuses the last name.
pub async fn keep_name(
    data_dir: PathBuf,
    mut stored: Stored,
    mut current: String,
    mut names: watch::Receiver<String>,
    mut asked: watch::Receiver<String>,
    lost: watch::Sender<bool>,
) {
    let mut unsaved: Option<String> = None;
    loop {
        // Names first: what the screen just asked is newer than what the player echoes.
        let name = tokio::select! {
            biased;
            heard = names.changed() => {
                if heard.is_err() {
                    return;
                }
                names.borrow_and_update().clone()
            }
            Ok(()) = asked.changed() => asked.borrow_and_update().clone(),
            () = tokio::time::sleep(RETRY_DELAY), if unsaved.is_some() => {
                unsaved.clone().unwrap_or_default()
            }
        };
        // After a failure even the name last written is written again: the disk is in doubt.
        if name.trim().is_empty() || (name == current && unsaved.is_none()) {
            continue;
        }
        stored.name = Some(name.clone());
        let (dir, copy) = (data_dir.clone(), stored.clone());
        let written = tokio::task::spawn_blocking(move || save(&dir, &copy))
            .await
            .unwrap_or_else(|e| Err(io::Error::other(e)));
        match written {
            Ok(()) => {
                tracing::info!(name, "player renamed");
                current = name;
                unsaved = None;
            }
            Err(e) => {
                // One line per series of failures: retries go on as long as the disk refuses.
                if unsaved.is_none() {
                    tracing::error!("player name {name:?} not saved: {e}");
                }
                unsaved = Some(name);
            }
        }
        lost.send_if_modified(|was| std::mem::replace(was, unsaved.is_some()) != unsaved.is_some());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::logged;

    const DRAWN: Mac = Mac([0x02, 1, 2, 3, 4, 5]);

    fn sources() -> Sources {
        Sources {
            hostname: Some("host".into()),
            ..Sources::default()
        }
    }

    fn data_dir() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("data");
        (dir, data)
    }

    #[test]
    fn the_first_start_draws_a_mac_and_saves_it() {
        let (_dir, data) = data_dir();
        let (first, stored) = load(&data, &sources());
        assert_eq!(stored.mac, Some(first.mac.to_string()));
        assert_eq!(stored.name, None, "only a name set from LMS is kept");
        let on_disk: Stored = store::load(&data.join(FILE)).value;
        assert_eq!(on_disk, stored);
        let (second, _) = load(&data, &sources());
        assert_eq!(second, first, "same MAC and name on the next launch");
    }

    #[test]
    fn a_drawn_mac_is_unicast_and_locally_administered() {
        let macs: Vec<Mac> = (0..16).map(|_| random_mac()).collect();
        for mac in &macs {
            assert_eq!(mac.0[0] & 0x03, 0x02, "{mac}");
        }
        assert!(macs.windows(2).any(|w| w[0] != w[1]), "{macs:?}");
    }

    #[test]
    fn the_config_mac_wins_and_is_not_stored() {
        let mut stored = Stored {
            mac: Some("02:aa:aa:aa:aa:aa".into()),
            name: None,
        };
        let src = Sources {
            config_mac: Some("02:bb:bb:bb:bb:bb".into()),
            ..sources()
        };
        let (id, dirty) = resolve(&mut stored, &src, || DRAWN);
        assert_eq!(id.mac.to_string(), "02:bb:bb:bb:bb:bb");
        assert!(!dirty);
        assert_eq!(stored.mac.as_deref(), Some("02:aa:aa:aa:aa:aa"));
    }

    #[test]
    fn a_stored_mac_is_kept_and_a_bad_one_is_replaced() {
        let mut stored = Stored {
            mac: Some("02:aa:aa:aa:aa:aa".into()),
            name: None,
        };
        let (id, dirty) = resolve(&mut stored, &sources(), || DRAWN);
        assert_eq!(
            (id.mac.to_string().as_str(), dirty),
            ("02:aa:aa:aa:aa:aa", false)
        );
        stored.mac = Some("not a mac".into());
        let (id, dirty) = resolve(&mut stored, &sources(), || DRAWN);
        assert_eq!((id.mac, dirty), (DRAWN, true));
        assert_eq!(stored.mac, Some(DRAWN.to_string()));
    }

    #[test]
    fn the_name_follows_its_precedence() {
        let mut stored = Stored {
            mac: Some(DRAWN.to_string()),
            name: Some("from lms".into()),
        };
        let all = Sources {
            config_mac: None,
            cli_name: Some("from cli".into()),
            config_name: Some("from config".into()),
            hostname: Some("host".into()),
        };
        let name = |stored: &mut Stored, src: &Sources| resolve(stored, src, || DRAWN).0.name;
        assert_eq!(name(&mut stored, &all), "from cli");
        let src = Sources {
            cli_name: None,
            ..all.clone()
        };
        assert_eq!(name(&mut stored, &src), "from lms");
        stored.name = Some("  ".into());
        assert_eq!(
            name(&mut stored, &src),
            "from config",
            "a blank name is skipped"
        );
        let src = Sources {
            config_name: None,
            ..src
        };
        assert_eq!(name(&mut stored, &src), "host");
        assert_eq!(name(&mut stored, &Sources::default()), FALLBACK_NAME);
    }

    #[test]
    fn only_a_name_on_the_command_line_is_fixed() {
        let with = |cli_name: Option<&str>| Sources {
            cli_name: cli_name.map(Into::into),
            ..sources()
        };
        assert!(with(Some("Kitchen")).name_is_fixed());
        assert!(!with(Some("  ")).name_is_fixed());
        assert!(!with(None).name_is_fixed());
    }

    #[test]
    fn a_corrupt_file_is_set_aside_and_replaced() {
        let (_dir, data) = data_dir();
        std::fs::create_dir_all(&data).unwrap();
        std::fs::write(data.join(FILE), "mac = [").unwrap();
        let (id, stored) = load(&data, &sources());
        assert_eq!(stored.mac, Some(id.mac.to_string()));
        assert!(data.join("identity.toml.bad").exists());
        let on_disk: Stored = store::load(&data.join(FILE)).value;
        assert_eq!(on_disk, stored);
    }

    #[test]
    fn an_unwritable_data_dir_still_gives_an_identity() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("file");
        std::fs::write(&file, "").unwrap();
        let ((id, _), log) = crate::tests::logged(|| load(&file.join("data"), &sources()));
        assert_eq!(id.name, "host");
        assert!(
            log.contains("ERROR") && log.contains("LMS will see a new player"),
            "{log}"
        );
        let configured = Sources {
            config_mac: Some("02:00:00:00:00:01".into()),
            ..sources()
        };
        let ((id, _), log) = crate::tests::logged(|| load(&file.join("data"), &configured));
        assert_eq!(id.mac.to_string(), "02:00:00:00:00:01");
        assert!(log.contains("not saved"), "{log}");
        assert!(
            !log.contains("new player"),
            "the configured MAC stays: {log}"
        );
    }

    /// A running `keep_name` and both ways a name reaches it.
    struct Keeper {
        names: watch::Sender<String>,
        asked: watch::Sender<String>,
        lost: watch::Receiver<bool>,
        task: tokio::task::JoinHandle<()>,
    }

    fn keeper(data: PathBuf, stored: Stored, current: &str) -> Keeper {
        let (names, heard) = watch::channel(current.to_owned());
        let (asked, renames) = watch::channel(current.to_owned());
        let (lost_tx, lost) = watch::channel(false);
        let task = tokio::spawn(keep_name(
            data,
            stored,
            current.to_owned(),
            heard,
            renames,
            lost_tx,
        ));
        Keeper {
            names,
            asked,
            lost,
            task,
        }
    }

    impl Keeper {
        async fn end(self) {
            drop(self.names);
            self.task.await.unwrap();
        }

        async fn until(&mut self, lost: bool) {
            let wait = self.lost.wait_for(|l| *l == lost);
            tokio::time::timeout(RETRY_DELAY * 2, wait)
                .await
                .expect("no change")
                .unwrap();
        }
    }

    fn on_disk(data: &Path) -> Option<String> {
        store::load::<Stored>(&data.join(FILE)).value.name
    }

    async fn until_on_disk(data: &Path, name: &str) {
        // A `store::load` here would delete the temporary file of the save it waits for.
        let line = format!("name = \"{name}\"");
        let written = async {
            while !std::fs::read_to_string(data.join(FILE)).is_ok_and(|text| text.contains(&line)) {
                tokio::task::yield_now().await;
            }
        };
        tokio::time::timeout(RETRY_DELAY, written)
            .await
            .expect("not written");
    }

    /// A data folder that cannot be made: a file is in the way.
    fn blocked() -> (tempfile::TempDir, PathBuf) {
        let (dir, data) = data_dir();
        std::fs::write(&data, "").unwrap();
        (dir, data)
    }

    #[tokio::test]
    async fn a_name_set_from_lms_survives_a_restart() {
        let (_dir, data) = data_dir();
        let (id, stored) = load(&data, &sources());
        let keeper = keeper(data.clone(), stored, &id.name);
        keeper.names.send_replace(String::new());
        keeper.names.send_replace("Kitchen".into());
        keeper.end().await;
        let (again, stored) = load(&data, &sources());
        assert_eq!(again.name, "Kitchen");
        assert_eq!(
            (again.mac, stored.name.as_deref()),
            (id.mac, Some("Kitchen"))
        );
        let cli = Sources {
            cli_name: Some("Bedroom".into()),
            ..sources()
        };
        assert_eq!(load(&data, &cli).0.name, "Bedroom", "-n still wins");
    }

    #[tokio::test]
    async fn a_rename_from_the_screen_does_not_wait_for_the_player() {
        let (_dir, data) = data_dir();
        let (id, stored) = load(&data, &sources());
        let keeper = keeper(data.clone(), stored, &id.name);
        keeper.asked.send_replace("Loft".into());
        until_on_disk(&data, "Loft").await;
        std::fs::remove_file(data.join(FILE)).unwrap();
        keeper.names.send_replace("Loft".into());
        keeper.end().await;
        assert_eq!(on_disk(&data), None, "the echo is not written again");
    }

    #[tokio::test]
    async fn the_current_name_echoed_by_lms_is_not_stored() {
        let (_dir, data) = data_dir();
        let (id, stored) = load(&data, &sources());
        let keeper = keeper(data.clone(), stored, &id.name);
        keeper.names.send_replace("host".into());
        keeper.end().await;
        assert_eq!(on_disk(&data), None);
    }

    #[tokio::test(start_paused = true)]
    async fn the_same_name_sent_again_is_tried_again() {
        let (_dir, data) = blocked();
        let mut keeper = keeper(data.clone(), Stored::default(), "a");
        keeper.asked.send_replace("b".into());
        keeper.until(true).await;
        std::fs::remove_file(&data).unwrap();
        let sent_at = tokio::time::Instant::now();
        keeper.asked.send_replace("b".into());
        keeper.until(false).await;
        assert!(sent_at.elapsed() < RETRY_DELAY);
        assert_eq!(on_disk(&data).as_deref(), Some("b"));
        keeper.end().await;
    }

    #[tokio::test(start_paused = true)]
    async fn a_refused_name_is_retried_alone() {
        let (_dir, data) = blocked();
        let mut keeper = keeper(data.clone(), Stored::default(), "a");
        keeper.asked.send_replace("b".into());
        keeper.until(true).await;
        std::fs::remove_file(&data).unwrap();
        let failed_at = tokio::time::Instant::now();
        keeper.until(false).await;
        assert!(failed_at.elapsed() >= RETRY_DELAY);
        assert_eq!(on_disk(&data).as_deref(), Some("b"));
        keeper.end().await;
    }

    #[tokio::test(start_paused = true)]
    async fn after_a_failure_any_other_name_is_written() {
        for name in ["c", "a"] {
            let (_dir, data) = blocked();
            let mut keeper = keeper(data.clone(), Stored::default(), "a");
            keeper.asked.send_replace("b".into());
            keeper.until(true).await;
            std::fs::remove_file(&data).unwrap();
            keeper.names.send_replace(name.into());
            keeper.until(false).await;
            assert_eq!(on_disk(&data).as_deref(), Some(name));
            keeper.end().await;
        }
    }

    #[test]
    fn a_series_of_refused_writes_is_logged_once() {
        let (_dir, data) = blocked();
        let ((), log) = logged(|| {
            let io = tokio::runtime::Builder::new_current_thread()
                .enable_time()
                .start_paused(true)
                .build()
                .unwrap();
            io.block_on(async {
                let mut keeper = keeper(data.clone(), Stored::default(), "a");
                keeper.asked.send_replace("b".into());
                keeper.until(true).await;
                keeper.names.send_replace("c".into());
                keeper.end().await;
            });
        });
        assert_eq!(log.matches("not saved").count(), 1, "{log}");
    }
}
