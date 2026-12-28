//! The cities of the "Time zone" page and their local time.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, OnceLock};
use std::time::Instant;

use jiff::Timestamp;
use jiff::tz::{TimeZone, TimeZoneDatabase};
use melosik_core::{UTC_ZONE, ZoneList};
use tokio::sync::Notify;

use crate::clock::POSIX_ZONES;

/// The zones of the list, read once so that a row in sight costs no disk access.
#[derive(Clone, Default)]
pub struct ZoneTimes(Arc<OnceLock<HashMap<String, TimeZone>>>);

impl ZoneTimes {
    /// Hour and minute, `None` before the list and for a name it does not hold.
    pub fn at(&self, zone: &str, now: Timestamp) -> Option<(u8, u8)> {
        let local = self.0.get()?.get(zone)?.to_datetime(now);
        // An hour and a minute of the day fit.
        #[allow(clippy::cast_sign_loss)]
        Some((local.hour() as u8, local.minute() as u8))
    }
}

type Zones = (ZoneList, HashMap<String, TimeZone>);

/// Reads the zones the first time a clock page opens: hundreds of files, for a page few open.
/// A reading that failed is tried again the next time one opens.
pub async fn offer(watched: Arc<Notify>, times: ZoneTimes, post: impl FnOnce(Arc<ZoneList>)) {
    let read = || read(jiff::tz::db(), Path::new(POSIX_ZONES));
    offer_from(watched, times, post, read).await;
}

async fn offer_from(
    watched: Arc<Notify>,
    times: ZoneTimes,
    post: impl FnOnce(Arc<ZoneList>),
    read: impl Fn() -> Zones + Clone + Send + 'static,
) {
    let (list, zones) = loop {
        watched.notified().await;
        match tokio::task::spawn_blocking(read.clone()).await {
            Ok(read) => break read,
            Err(error) => tracing::error!(%error, "time zones not listed"),
        }
    };
    // Before the list: a row in sight asks for its time at once.
    let _ = times.0.set(zones);
    post(Arc::new(list));
}

/// The `posix` folder holds what the links above it hide, see `clock::find_zone`.
fn read(system: &TimeZoneDatabase, posix: &Path) -> Zones {
    let started = Instant::now();
    // It lies above the folder; without it every name is listed.
    let table = posix.parent().map(|folder| folder.join("zone.tab"));
    let table = table.and_then(|path| std::fs::read_to_string(path).ok());
    let posix = TimeZoneDatabase::from_dir(posix).unwrap_or_else(|_| TimeZoneDatabase::none());
    let names: Vec<String> = system
        .available()
        .chain(posix.available())
        .map(|name| name.as_str().to_owned())
        .collect();
    let list = ZoneList::current(&names, &table.unwrap_or_default());
    let mut zones: HashMap<_, _> = list
        .0
        .iter()
        .flat_map(|region| &region.cities)
        .filter_map(|city| {
            let zone = posix.get(&city.zone).or_else(|_| system.get(&city.zone));
            Some((city.zone.clone(), zone.ok()?))
        })
        .collect();
    zones.insert(UTC_ZONE.into(), TimeZone::UTC);
    let ms = started.elapsed().as_millis();
    tracing::info!(zones = zones.len(), ms, "time zones listed");
    (list, zones)
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::symlink;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;
    use crate::clock::tests::tzif;

    fn cities(list: &ZoneList) -> Vec<&str> {
        let regions = list.0.iter();
        regions
            .flat_map(|r| r.cities.iter().map(|c| c.zone.as_str()))
            .collect()
    }

    #[test]
    fn a_city_behind_a_link_and_one_read_twice_are_listed_once() {
        let folder = tempfile::tempdir().unwrap();
        let posix = folder.path().join("posix");
        for region in ["Europe", "Asia"] {
            std::fs::create_dir_all(posix.join(region)).unwrap();
        }
        for zone in ["Europe/Paris", "Asia/Tokyo"] {
            std::fs::write(posix.join(zone), tzif()).unwrap();
        }
        symlink("posix/Europe", folder.path().join("Europe")).unwrap();
        // Seen from above too, unlike the folder that is a link.
        std::fs::create_dir(folder.path().join("Asia")).unwrap();
        std::fs::write(folder.path().join("Asia/Tokyo"), tzif()).unwrap();
        let system = TimeZoneDatabase::from_dir(folder.path()).unwrap();

        let (list, zones) = read(&system, &posix);
        assert_eq!(cities(&list), ["Asia/Tokyo", "Europe/Paris"]);
        let times = ZoneTimes::default();
        times.0.set(zones).unwrap();
        let noon = Timestamp::from_second(12 * 3600).unwrap();
        assert_eq!(times.at("Europe/Paris", noon), Some((13, 0)));
        assert_eq!(times.at("Asia/Tokyo", noon), Some((13, 0)));
        assert_eq!(times.at("UTC", noon), Some((12, 0)));
        assert_eq!(times.at("Europe/Nowhere", noon), None);
    }

    #[test]
    fn an_old_name_is_listed_only_without_a_table_to_tell_it() {
        let folder = tempfile::tempdir().unwrap();
        let posix = folder.path().join("posix");
        std::fs::create_dir_all(posix.join("Asia")).unwrap();
        for zone in ["Asia/Calcutta", "Asia/Kolkata"] {
            std::fs::write(posix.join(zone), tzif()).unwrap();
        }
        let zones = || {
            let (list, zones) = read(&TimeZoneDatabase::none(), &posix);
            assert_eq!(zones.len(), cities(&list).len() + 1, "UTC besides");
            cities(&list).join(" ")
        };
        assert_eq!(zones(), "Asia/Calcutta Asia/Kolkata");

        let table = folder.path().join("zone.tab");
        let line = b"IN\t+2232+08822\tAsia/Kolkata\n";
        std::fs::write(&table, line).unwrap();
        assert_eq!(zones(), "Asia/Kolkata");

        std::fs::write(&table, [line.as_slice(), b"\xff\n"].concat()).unwrap();
        assert_eq!(zones(), "Asia/Calcutta Asia/Kolkata", "not a text");
    }

    #[test]
    fn without_a_zone_file_only_utc_has_a_time() {
        let absent = Path::new("/nonexistent/zoneinfo");
        let (list, zones) = read(&TimeZoneDatabase::none(), absent);
        assert_eq!(list, ZoneList::default());
        assert_eq!(zones.keys().collect::<Vec<_>>(), ["UTC"]);
    }

    #[tokio::test]
    async fn the_zones_are_read_when_a_page_first_opens_and_only_then() {
        let (watched, times) = (Arc::new(Notify::new()), ZoneTimes::default());
        let posted = Arc::new(Mutex::new(Vec::new()));
        let posts = posted.clone();
        let post = move |list| posts.lock().unwrap().push(list);
        let task = tokio::spawn(offer(watched.clone(), times.clone(), post));
        tokio::task::yield_now().await;
        assert!(posted.lock().unwrap().is_empty() && !task.is_finished());
        assert_eq!(times.at("UTC", Timestamp::UNIX_EPOCH), None);

        watched.notify_one();
        task.await.unwrap();
        assert_eq!(posted.lock().unwrap().len(), 1);
        assert_eq!(times.at("UTC", Timestamp::UNIX_EPOCH), Some((0, 0)));
    }

    #[tokio::test]
    async fn a_reading_that_failed_is_tried_again_when_a_page_opens() {
        let (watched, times) = (Arc::new(Notify::new()), ZoneTimes::default());
        let posted = Arc::new(Mutex::new(Vec::new()));
        let posts = posted.clone();
        let post = move |list| posts.lock().unwrap().push(list);
        let tries = Arc::new(AtomicUsize::new(0));
        let count = tries.clone();
        let fake = move || {
            assert!(count.fetch_add(1, Ordering::SeqCst) > 0, "first reading");
            read(
                &TimeZoneDatabase::none(),
                Path::new("/nonexistent/zoneinfo"),
            )
        };
        let task = tokio::spawn(offer_from(watched.clone(), times, post, fake));

        watched.notify_one();
        while tries.load(Ordering::SeqCst) == 0 {
            tokio::task::yield_now().await;
        }
        assert!(posted.lock().unwrap().is_empty() && !task.is_finished());
        watched.notify_one();
        task.await.unwrap();
        assert_eq!(tries.load(Ordering::SeqCst), 2);
        assert_eq!(posted.lock().unwrap().len(), 1);
    }
}
