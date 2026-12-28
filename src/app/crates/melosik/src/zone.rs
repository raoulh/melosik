//! The time zone of the whole process: the screen, the night and the alarm read this one, so
//! that they never differ.

use std::time::Duration;

use jiff::tz::TimeZone;
use jiff::{Timestamp, Zoned};
use tokio::sync::watch;
use tokio::task::JoinSet;

use crate::READ_TIMEOUT;

/// How often the zone of the system is read again. jiff keeps it for a few minutes more.
pub const ZONE_PERIOD: Duration = Duration::from_secs(60);

#[derive(Clone)]
pub struct Zones {
    /// Read without any file access: also for the UI thread.
    pub used: watch::Receiver<TimeZone>,
}

impl Zones {
    pub fn now(&self) -> Zoned {
        Timestamp::now().to_zoned(self.used.borrow().clone())
    }
}

/// `named` is the zone the device tells by its name, used before the one of the system.
pub fn spawn(tasks: &mut JoinSet<()>, named: watch::Receiver<Option<TimeZone>>) -> Zones {
    let zone = system_zone();
    if zone.is_none() {
        tracing::error!("no system time zone: UTC is used");
    }
    let (used_tx, used) = watch::channel(zone.clone().unwrap_or(TimeZone::UTC));
    tasks.spawn(zones(system_zone, zone, named, used_tx));
    Zones { used }
}

fn system_zone() -> Option<TimeZone> {
    TimeZone::try_system().ok()
}

/// Follows `named` at once, or without it the zone that `read` gives every [`ZONE_PERIOD`].
/// Without either, the last zone stays; both changes are logged once.
pub async fn zones<F>(
    read: F,
    mut last: Option<TimeZone>,
    mut named: watch::Receiver<Option<TimeZone>>,
    used: watch::Sender<TimeZone>,
) where
    F: Fn() -> Option<TimeZone> + Clone + Send + 'static,
{
    while !used.is_closed() {
        tokio::select! {
            () = tokio::time::sleep(ZONE_PERIOD) => {}
            Ok(()) = named.changed() => {}
        }
        let told = named.borrow_and_update().clone();
        let zone = if told.is_some() {
            told
        } else {
            let read = tokio::task::spawn_blocking(read.clone());
            // A read that hangs or fails tells nothing about the zone.
            let Ok(Ok(zone)) = tokio::time::timeout(READ_TIMEOUT, read).await else {
                continue;
            };
            zone
        };
        if zone == last {
            continue;
        }
        match &zone {
            None => tracing::error!("system time zone gone: the last one stays"),
            Some(tz) => {
                tracing::info!(zone = tz.iana_name(), "time zone changed");
                used.send_replace(tz.clone());
            }
        }
        last = zone;
    }
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;
    use std::sync::{Arc, Mutex};

    use super::*;

    const TICK: Duration = Duration::from_secs(1);

    fn paris() -> TimeZone {
        TimeZone::fixed(jiff::tz::offset(1))
    }

    #[tokio::test(start_paused = true)]
    async fn a_change_of_the_system_is_followed_and_the_last_zone_stays_without_one() {
        let reads = Arc::new(Mutex::new(VecDeque::from([
            Some(TimeZone::UTC),
            Some(paris()),
            None,
            None,
            Some(paris()),
        ])));
        let (tx, mut used) = watch::channel(TimeZone::UTC);
        // Without a command its end is gone from the start.
        let (_, named) = watch::channel(None);
        let task = tokio::spawn(zones(
            move || reads.lock().unwrap().pop_front().flatten(),
            Some(TimeZone::UTC),
            named,
            tx,
        ));
        tokio::time::sleep(ZONE_PERIOD + TICK).await;
        assert!(!used.has_changed().unwrap());
        tokio::time::sleep(ZONE_PERIOD).await;
        assert_eq!(*used.borrow_and_update(), paris());
        for _ in 0..2 {
            tokio::time::sleep(ZONE_PERIOD).await;
            assert!(!used.has_changed().unwrap());
        }
        tokio::time::sleep(ZONE_PERIOD).await;
        assert_eq!(*used.borrow(), paris());
        drop(used);
        tokio::time::timeout(ZONE_PERIOD * 2, task)
            .await
            .expect("ends with its readers")
            .unwrap();
    }

    #[tokio::test(start_paused = true)]
    async fn the_zone_of_the_device_goes_before_the_one_of_the_system() {
        let (tx, used) = watch::channel(TimeZone::UTC);
        let (name, named) = watch::channel(None);
        let task = tokio::spawn(zones(|| Some(TimeZone::UTC), None, named, tx));
        name.send_replace(Some(paris()));
        tokio::time::sleep(TICK).await;
        assert_eq!(*used.borrow(), paris());
        tokio::time::sleep(ZONE_PERIOD * 2).await;
        assert_eq!(*used.borrow(), paris());
        // A name the zone files do not know.
        name.send_replace(None);
        tokio::time::sleep(TICK).await;
        assert_eq!(*used.borrow(), TimeZone::UTC);
        task.abort();
    }

    #[tokio::test]
    async fn the_system_gives_the_first_zone() {
        let mut tasks = JoinSet::new();
        let zones = spawn(&mut tasks, watch::channel(None).1);
        let system = TimeZone::try_system().ok();
        let expected = system.unwrap_or(TimeZone::UTC);
        assert_eq!(*zones.now().time_zone(), expected);
    }
}
