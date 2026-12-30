use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use melosik_alarm::{AlarmAction, AlarmConfig, LocalAlarm, Saved, Scheduler};
use melosik_core::{AmbientView, ClockField, CommandSink, Mac, ServerTarget, UiCommand, UiUpdate};
use tokio::task::{JoinHandle, JoinSet};

use super::*;
use crate::commands::CommandQueue;
use crate::{alarm, night, zone};

const S: fn(u64) -> Duration = Duration::from_secs;
/// 2026-12-15 12:00:00 UTC.
const NOON: i64 = 1_797_336_000;
const LATER: ClockStep = ClockStep {
    field: ClockField::Hour,
    up: true,
};

/// What the command of a device keeps and does.
#[derive(Debug)]
struct Device {
    zone: String,
    network_time: bool,
    synced: bool,
    time: i64,
    /// How long a change takes.
    slow: Duration,
    /// Prints this instead of its settings.
    babbles: Option<String>,
    fails: bool,
    calls: Vec<String>,
}

impl Device {
    fn run(&mut self, args: &[String]) -> Result<String, String> {
        if self.fails {
            return Err("failed".into());
        }
        let args: Vec<_> = args.iter().map(String::as_str).collect();
        match args[..] {
            ["status"] => return Ok(self.babbles.clone().unwrap_or_else(|| self.status())),
            ["zone", name] => self.zone = name.into(),
            ["network", switch] => self.network_time = switch == "on",
            ["set", _] if self.network_time => return Err("network time is on".into()),
            ["set", to] => self.time = to.parse().unwrap(),
            _ => panic!("unknown call: {args:?}"),
        }
        Ok(String::new())
    }

    fn status(&self) -> String {
        let network = if self.network_time { "on" } else { "off" };
        let synced = if self.synced { "yes" } else { "no" };
        let zone = &self.zone;
        format!("zone={zone}\nnetwork_time={network}\nsynced={synced}")
    }
}

type Posts = Arc<Mutex<Vec<Option<ClockSettings>>>>;

struct Bed {
    device: Arc<Mutex<Device>>,
    commands: mpsc::Sender<ClockCommand>,
    posts: Posts,
    named: watch::Receiver<Option<TimeZone>>,
    alarm: mpsc::Receiver<AlarmInput>,
    task: JoinHandle<()>,
}

impl Bed {
    /// By hand, in UTC.
    fn new(change: impl FnOnce(&mut Device)) -> Self {
        let mut device = Device {
            zone: "UTC".into(),
            network_time: false,
            synced: false,
            time: NOON,
            slow: Duration::ZERO,
            babbles: None,
            fails: false,
            calls: Vec::new(),
        };
        change(&mut device);
        let device = Arc::new(Mutex::new(device));
        let ran = device.clone();
        let call = move |args: Vec<String>| {
            let device = ran.clone();
            async move {
                let slow = {
                    let mut device = device.lock().unwrap();
                    device.calls.push(args.join(" "));
                    device.slow
                };
                if args != [STATUS] {
                    sleep(slow).await;
                }
                device.lock().unwrap().run(&args)
            }
        };
        let told = device.clone();
        let clock = move || Timestamp::from_second(told.lock().unwrap().time).unwrap();
        let posts = Posts::default();
        let posted = posts.clone();
        let post = move |s| posted.lock().unwrap().push(s);
        let (commands, received) = mpsc::channel(COMMAND_QUEUE);
        let (named_tx, named) = watch::channel(None);
        let (alarm_tx, alarm) = mpsc::channel(16);
        let links = Links {
            named: named_tx,
            zone: watch::channel(TimeZone::UTC).1,
            alarm: alarm_tx,
            watched: Arc::default(),
        };
        let task = tokio::spawn(run(call, received, links, clock, post));
        Self {
            device,
            commands,
            posts,
            named,
            alarm,
            task,
        }
    }

    async fn send(&self, command: ClockCommand) {
        self.commands.send(command).await.unwrap();
    }

    /// The calls since the last time, once everything asked is done.
    async fn calls(&self) -> Vec<String> {
        sleep(Duration::from_millis(10)).await;
        std::mem::take(&mut self.device.lock().unwrap().calls)
    }

    /// Without the count of changes, which has its own test.
    fn posts(&self) -> Vec<Option<ClockSettings>> {
        let mut posts = std::mem::take(&mut *self.posts.lock().unwrap());
        for settings in posts.iter_mut().flatten() {
            settings.changes = 0;
        }
        posts
    }

    fn device(&self, change: impl FnOnce(&mut Device)) {
        change(&mut self.device.lock().unwrap());
    }
}

fn settings(zone: &str, network_time: bool, failed: Option<ClockChange>) -> Option<ClockSettings> {
    Some(ClockSettings {
        zone: zone.into(),
        network_time,
        synced: false,
        failed,
        changes: 0,
    })
}

/// A zone one hour ahead of UTC all year, as a version 1 TZif file.
pub(crate) fn tzif() -> Vec<u8> {
    let mut file = b"TZif".to_vec();
    file.resize(20, 0);
    // UT and standard indicators, leap seconds, transitions, local time types, name bytes.
    for count in [0u32, 0, 0, 0, 1, 4] {
        file.extend(count.to_be_bytes());
    }
    file.extend(3600i32.to_be_bytes());
    file.extend([0, 0]);
    file.extend(b"CET\0");
    file
}

#[test]
fn a_name_behind_a_linked_folder_is_found_in_the_posix_folder() {
    let folder = tempfile::tempdir().unwrap();
    let posix = folder.path().join("posix");
    std::fs::create_dir_all(posix.join("Europe")).unwrap();
    std::fs::write(posix.join("Europe/Paris"), tzif()).unwrap();
    std::os::unix::fs::symlink("posix/Europe", folder.path().join("Europe")).unwrap();
    let system = TimeZoneDatabase::from_dir(folder.path()).unwrap();
    assert!(system.get("Europe/Paris").is_err(), "the trap is gone");

    let zone = find_zone("Europe/Paris", &system, &posix).unwrap();
    assert_eq!(zone.iana_name(), Some("Europe/Paris"));
    assert_eq!(zone.to_offset(Timestamp::UNIX_EPOCH), jiff::tz::offset(1));

    for posix in [posix.as_path(), &folder.path().join("absent")] {
        let error = find_zone("Europe/Nowhere", &system, posix).unwrap_err();
        assert!(error.to_string().contains("Europe/Nowhere"), "{error}");
    }
}

#[test]
fn a_status_is_three_known_lines_in_any_order() {
    let full = Status {
        zone: "Europe/Paris".into(),
        network_time: true,
        synced: false,
    };
    for text in [
        "zone=Europe/Paris\nnetwork_time=on\nsynced=no",
        "synced=no\r\nzone=Europe/Paris\r\n\r\n  network_time=on \r\n",
        "rtc=ok\nsynced=no\nno value here\nnetwork_time=on\nzone=Europe/Paris\n",
    ] {
        assert_eq!(Status::parse(text), Ok(full.clone()), "{text:?}");
    }
    for (text, why) in [
        ("", "no zone"),
        ("network_time=on\nsynced=no", "no zone"),
        ("zone=\nnetwork_time=on\nsynced=no", "empty zone"),
        ("zone=UTC\nsynced=no", "no network_time"),
        ("zone=UTC\nnetwork_time=on", "no synced"),
        (
            "zone=UTC\nnetwork_time=yes\nsynced=no",
            "network_time is neither on nor off: \"yes\"",
        ),
        (
            "zone=UTC\nnetwork_time=off\nsynced=",
            "synced is neither yes nor no",
        ),
        (
            "zone=UTC\nnetwork_time=on\nsynced=y",
            "synced is neither yes nor no",
        ),
    ] {
        let failed = Status::parse(text).unwrap_err();
        assert!(failed.starts_with(why), "{text:?}: {failed}");
    }
}

#[tokio::test(start_paused = true)]
async fn the_settings_are_read_at_the_start_then_only_while_a_page_asks() {
    let bed = Bed::new(|_| ());
    assert_eq!(bed.calls().await, ["status"]);
    assert_eq!(bed.posts(), [settings("UTC", false, None)]);
    sleep(S(3600)).await;
    assert!(bed.calls().await.is_empty());

    bed.send(ClockCommand::Watch(true)).await;
    assert_eq!(bed.calls().await, ["status"], "at once");
    sleep(REFRESH * 3).await;
    assert_eq!(bed.calls().await, ["status"; 3]);
    assert!(bed.posts().is_empty(), "nothing changed");
    bed.device(|d| d.zone = "Asia/Tokyo".into());
    sleep(REFRESH).await;
    assert_eq!(bed.posts(), [settings("Asia/Tokyo", false, None)]);

    bed.send(ClockCommand::Watch(false)).await;
    bed.calls().await;
    sleep(S(3600)).await;
    assert!(bed.calls().await.is_empty());
    drop(bed.commands);
    bed.task.await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn a_change_is_told_as_the_device_has_it() {
    let bed = Bed::new(|_| ());
    bed.calls().await;
    bed.posts();
    bed.send(ClockCommand::Zone("Europe/Paris".into())).await;
    assert_eq!(bed.calls().await, ["zone Europe/Paris", "status"]);
    assert_eq!(bed.posts(), [settings("Europe/Paris", false, None)]);
    let paris = bed.named.borrow().clone().unwrap();
    assert_eq!(paris.iana_name(), Some("Europe/Paris"));
    bed.send(ClockCommand::NetworkTime(true)).await;
    assert_eq!(bed.calls().await, ["network on", "status"]);
    assert_eq!(bed.posts(), [settings("Europe/Paris", true, None)]);
}

#[tokio::test(start_paused = true)]
async fn what_is_asked_during_a_slow_call_is_merged() {
    let bed = Bed::new(|d| d.slow = S(3));
    bed.calls().await;
    bed.send(ClockCommand::Zone("Europe/Rome".into())).await;
    sleep(S(1)).await;
    for name in ["Europe/Oslo", "Asia/Tokyo"] {
        bed.send(ClockCommand::Zone(name.into())).await;
    }
    bed.send(ClockCommand::NetworkTime(true)).await;
    bed.send(ClockCommand::NetworkTime(false)).await;
    // More than the queue holds.
    for _ in 0..COMMAND_QUEUE * 2 {
        bed.send(ClockCommand::Step(LATER)).await;
    }
    sleep(S(30)).await;
    let calls = bed.calls().await;
    assert_eq!(
        calls[..6],
        [
            "zone Europe/Rome",
            "status",
            "zone Asia/Tokyo",
            "status",
            "network off",
            "status"
        ]
    );
    let shown = Timestamp::from_second(NOON).unwrap();
    let shown = shown.to_zoned(TimeZone::get("Asia/Tokyo").unwrap());
    let to = stepped(&shown, &[LATER; COMMAND_QUEUE * 2]);
    assert_eq!(
        calls[6..],
        [format!("set {}", to.as_second()), "status".into()]
    );
}

#[tokio::test(start_paused = true)]
async fn a_step_still_waiting_is_dropped_when_the_pages_are_left() {
    let bed = Bed::new(|d| d.slow = S(3));
    bed.calls().await;
    bed.send(ClockCommand::Watch(true)).await;
    bed.send(ClockCommand::Step(LATER)).await;
    sleep(S(1)).await;
    bed.send(ClockCommand::Step(LATER)).await;
    bed.send(ClockCommand::Step(LATER)).await;
    bed.send(ClockCommand::Watch(false)).await;
    sleep(S(30)).await;
    let calls = bed.calls().await;
    let sets = calls.iter().filter(|c| c.starts_with("set ")).count();
    assert_eq!(sets, 1, "{calls:?}");
}

#[tokio::test(start_paused = true)]
async fn what_is_not_a_step_stays_when_the_pages_are_left() {
    let bed = Bed::new(|d| d.slow = S(3));
    bed.calls().await;
    bed.send(ClockCommand::Watch(true)).await;
    bed.send(ClockCommand::Zone("Europe/Rome".into())).await;
    sleep(S(1)).await;
    bed.send(ClockCommand::Zone("Asia/Tokyo".into())).await;
    bed.send(ClockCommand::NetworkTime(true)).await;
    bed.send(ClockCommand::Watch(false)).await;
    sleep(S(30)).await;
    let calls = bed.calls().await;
    assert!(calls.contains(&"zone Asia/Tokyo".into()), "{calls:?}");
    assert!(calls.contains(&"network on".into()), "{calls:?}");
}

#[tokio::test(start_paused = true)]
async fn the_same_failure_twice_is_told_twice() {
    let bed = Bed::new(|_| ());
    bed.calls().await;
    bed.posts();
    bed.device(|d| d.fails = true);
    for _ in 0..2 {
        bed.send(ClockCommand::Zone("Europe/Rome".into())).await;
        bed.calls().await;
    }
    let failed = Some(ClockChange::Zone("Europe/Rome".into()));
    let told: Vec<_> = bed.posts().into_iter().map(|s| s.unwrap().failed).collect();
    assert_eq!(told, [failed.clone(), None, failed]);
}

#[test]
fn a_switch_asked_again_leaves_its_first_place() {
    let mut jobs = Jobs::default();
    jobs.network_time(true);
    jobs.step(LATER);
    jobs.zone("UTC".into());
    jobs.network_time(false);
    jobs.step(LATER);
    jobs.step(LATER);
    let expected = [
        Job::Steps(vec![LATER]),
        Job::Zone("UTC".into()),
        Job::NetworkTime(false),
        Job::Steps(vec![LATER; 2]),
    ];
    assert_eq!(jobs.0, expected);
}

#[tokio::test(start_paused = true)]
async fn a_step_sets_the_nearest_second_and_the_alarm_is_told() {
    let mut bed = Bed::new(|_| ());
    bed.calls().await;
    bed.send(ClockCommand::Step(LATER)).await;
    let set = format!("set {}", NOON + 3600);
    assert_eq!(bed.calls().await, [set.as_str(), "status"]);
    assert_eq!(
        bed.alarm.try_recv(),
        Ok(AlarmInput::ClockSet { by_hand: true })
    );
    assert!(bed.alarm.try_recv().is_err());
    let told = settings("UTC", false, None);
    assert_eq!(bed.posts(), [told.clone(), told], "the clock moved");
    for (ms, second) in [(499, 0), (500, 1), (999, 1)] {
        let at = Timestamp::from_millisecond(NOON * 1000 + ms).unwrap();
        assert_eq!(nearest_second(at), NOON + second);
    }
}

#[tokio::test(start_paused = true)]
async fn a_step_refused_by_the_network_time_is_told_until_a_change_is_taken() {
    let bed = Bed::new(|_| ());
    bed.send(ClockCommand::Watch(true)).await;
    bed.calls().await;
    bed.posts();
    // Switched on by something else since the last reading.
    bed.device(|d| d.network_time = true);
    bed.send(ClockCommand::Step(LATER)).await;
    bed.calls().await;
    let failed = Some(ClockChange::Time);
    assert_eq!(bed.posts(), [settings("UTC", true, failed.clone())]);
    assert_eq!(bed.device.lock().unwrap().time, NOON);
    sleep(REFRESH).await;
    assert!(bed.posts().is_empty(), "still told");
    bed.send(ClockCommand::NetworkTime(false)).await;
    bed.calls().await;
    let cleared = settings("UTC", true, None);
    assert_eq!(bed.posts(), [cleared, settings("UTC", false, None)]);
}

#[tokio::test(start_paused = true)]
async fn a_page_opened_again_does_not_tell_the_last_failure() {
    let bed = Bed::new(|d| d.network_time = true);
    bed.send(ClockCommand::Watch(true)).await;
    bed.calls().await;
    bed.send(ClockCommand::Step(LATER)).await;
    bed.calls().await;
    bed.send(ClockCommand::Watch(false)).await;
    bed.calls().await;
    let failed = Some(ClockChange::Time);
    assert_eq!(bed.posts().last(), Some(&settings("UTC", true, failed)));
    bed.device(|d| d.slow = S(3));
    bed.send(ClockCommand::Watch(true)).await;
    bed.calls().await;
    assert_eq!(bed.posts(), [settings("UTC", true, None)]);
}

#[tokio::test(start_paused = true)]
async fn every_change_of_the_zone_or_the_switch_is_told_when_it_ends() {
    let bed = Bed::new(|_| ());
    bed.calls().await;
    let counted = || {
        let posts = std::mem::take(&mut *bed.posts.lock().unwrap());
        let count = |s: Option<ClockSettings>| s.unwrap().changes;
        posts.into_iter().map(count).collect::<Vec<_>>()
    };
    assert_eq!(counted(), [0]);
    let paris = ClockCommand::Zone("Europe/Paris".into());
    for ended in [1, 2] {
        // The second one changes nothing.
        bed.send(paris.clone()).await;
        bed.calls().await;
        assert_eq!(counted(), [ended]);
    }
    bed.device(|d| d.fails = true);
    for ended in [3, 4] {
        // The second one fails as the first did.
        bed.send(ClockCommand::NetworkTime(true)).await;
        bed.calls().await;
        assert_eq!(counted().last(), Some(&ended));
    }
    bed.send(ClockCommand::Step(LATER)).await;
    bed.calls().await;
    assert_eq!(counted().last(), Some(&4), "a step is nothing to wait for");
}

#[tokio::test(start_paused = true)]
async fn a_failing_device_keeps_the_settings_read_before() {
    let bed = Bed::new(|_| ());
    bed.calls().await;
    bed.posts();
    bed.device(|d| d.fails = true);
    bed.send(ClockCommand::Watch(true)).await;
    sleep(REFRESH).await;
    assert_eq!(bed.calls().await.len(), 2);
    assert!(bed.posts().is_empty());
    let zone = "Europe/Paris".to_owned();
    bed.send(ClockCommand::Zone(zone.clone())).await;
    bed.calls().await;
    let failed = Some(ClockChange::Zone(zone.clone()));
    assert_eq!(bed.posts(), [settings("UTC", false, failed)]);

    // Taken, but what the device has now is not known.
    bed.device(|d| {
        d.fails = false;
        d.babbles = Some("usage: clock".into());
    });
    bed.send(ClockCommand::NetworkTime(true)).await;
    bed.calls().await;
    let failed = Some(ClockChange::NetworkTime(true));
    let cleared = settings("UTC", false, None);
    assert_eq!(bed.posts(), [cleared, settings("UTC", false, failed)]);
    bed.device(|d| d.babbles = None);
    sleep(REFRESH).await;
    assert_eq!(bed.posts(), [settings("UTC", true, None)], "it was taken");
}

#[tokio::test(start_paused = true)]
async fn a_time_taken_is_not_told_as_refused_once_the_settings_are_read_again() {
    let bed = Bed::new(|_| ());
    bed.send(ClockCommand::Watch(true)).await;
    bed.calls().await;
    bed.posts();
    bed.device(|d| d.babbles = Some("usage: clock".into()));
    bed.send(ClockCommand::Step(LATER)).await;
    assert_eq!(bed.calls().await.len(), 2);
    let failed = Some(ClockChange::Time);
    assert_eq!(bed.posts(), [settings("UTC", false, failed.clone())]);
    bed.device(|d| d.babbles = None);
    sleep(REFRESH).await;
    assert_eq!(bed.calls().await, ["status"]);
    assert_eq!(bed.posts(), [settings("UTC", false, None)]);

    // Refused, and not read either: the reading that comes back does not make it taken.
    bed.device(|d| d.fails = true);
    bed.send(ClockCommand::Step(LATER)).await;
    bed.calls().await;
    bed.device(|d| d.fails = false);
    sleep(REFRESH).await;
    assert_eq!(bed.calls().await, ["status"]);
    assert_eq!(bed.posts(), [settings("UTC", false, failed)]);
}

#[tokio::test(start_paused = true)]
async fn a_device_that_stops_answering_is_asked_less_often() {
    let bed = Bed::new(|_| ());
    bed.calls().await;
    bed.device(|d| d.fails = true);
    bed.send(ClockCommand::Watch(true)).await;
    assert_eq!(bed.calls().await, ["status"]);
    sleep(REFRESH).await;
    assert_eq!(bed.calls().await, ["status"], "one failure may be a chance");
    sleep(SLOW_REFRESH - S(1)).await;
    assert!(bed.calls().await.is_empty());
    sleep(S(1)).await;
    assert_eq!(bed.calls().await, ["status"]);

    // Someone is there: a change brings the first pace back.
    bed.send(ClockCommand::NetworkTime(true)).await;
    assert_eq!(bed.calls().await, ["network on", "status"]);
    sleep(REFRESH).await;
    assert_eq!(bed.calls().await, ["status"]);
    bed.device(|d| d.fails = false);
    sleep(REFRESH).await;
    assert!(bed.calls().await.is_empty(), "slow again");
    sleep(SLOW_REFRESH - REFRESH).await;
    assert_eq!(bed.calls().await, ["status"]);
    sleep(REFRESH).await;
    assert_eq!(bed.calls().await, ["status"], "it answers again");
}

#[tokio::test(start_paused = true)]
async fn a_device_late_at_the_start_is_asked_again() {
    let bed = Bed::new(|d| d.fails = true);
    sleep(START_RETRY * 3 - S(1)).await;
    assert_eq!(bed.calls().await, ["status"; 3]);
    assert!(bed.posts().is_empty());
    bed.device(|d| d.fails = false);
    sleep(S(1)).await;
    assert_eq!(bed.calls().await, ["status"]);
    assert_eq!(bed.posts(), [settings("UTC", false, None)]);
}

#[tokio::test(start_paused = true)]
async fn a_device_silent_at_the_start_has_no_settings() {
    let bed = Bed::new(|d| d.babbles = Some("zone=UTC".into()));
    sleep(S(3600)).await;
    assert_eq!(bed.calls().await, ["status"; START_TRIES as usize]);
    assert_eq!(bed.posts(), [None]);
    assert!(bed.commands.is_closed());
    bed.task.await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn a_zone_the_files_do_not_know_leaves_the_one_of_the_system() {
    let bed = Bed::new(|_| ());
    bed.calls().await;
    assert!(bed.named.borrow().is_some());
    bed.device(|d| d.zone = "Mars/Olympus".into());
    bed.send(ClockCommand::Watch(true)).await;
    bed.calls().await;
    assert!(bed.named.borrow().is_none());
    assert_eq!(
        bed.posts().last(),
        Some(&settings("Mars/Olympus", false, None)),
        "shown as the device says it"
    );
}

#[tokio::test(start_paused = true)]
async fn the_first_network_time_is_told_to_the_alarm() {
    let mut bed = Bed::new(|d| d.network_time = true);
    bed.send(ClockCommand::Watch(true)).await;
    bed.calls().await;
    assert!(bed.alarm.try_recv().is_err());
    bed.device(|d| d.synced = true);
    sleep(REFRESH * 3).await;
    assert_eq!(
        bed.alarm.try_recv(),
        Ok(AlarmInput::ClockSet { by_hand: false })
    );
    assert!(bed.alarm.try_recv().is_err(), "once");
}

#[tokio::test(start_paused = true)]
async fn only_the_first_time_after_the_switch_counts_as_set_by_hand() {
    let mut bed = Bed::new(|_| ());
    bed.send(ClockCommand::Watch(true)).await;
    bed.send(ClockCommand::NetworkTime(true)).await;
    bed.calls().await;
    for by_hand in [true, false] {
        assert!(bed.alarm.try_recv().is_err(), "the clock has not moved yet");
        bed.device(|d| d.synced = true);
        sleep(REFRESH * 3).await;
        assert_eq!(bed.alarm.try_recv(), Ok(AlarmInput::ClockSet { by_hand }));
        assert!(bed.alarm.try_recv().is_err(), "once");
        bed.device(|d| d.synced = false);
        sleep(REFRESH * 3).await;
    }

    // Turned off before any time came, then on by something else.
    bed.send(ClockCommand::NetworkTime(true)).await;
    bed.calls().await;
    bed.send(ClockCommand::NetworkTime(false)).await;
    bed.calls().await;
    bed.device(|d| (d.network_time, d.synced) = (true, true));
    sleep(REFRESH).await;
    let by_network = AlarmInput::ClockSet { by_hand: false };
    assert_eq!(bed.alarm.try_recv(), Ok(by_network));
}

#[tokio::test(start_paused = true)]
async fn the_time_of_the_network_is_waited_for_without_a_page() {
    let by_hand = Ok(AlarmInput::ClockSet { by_hand: true });
    let mut bed = Bed::new(|_| ());
    bed.send(ClockCommand::NetworkTime(true)).await;
    bed.calls().await;
    sleep(REFRESH * 3).await;
    assert_eq!(bed.calls().await, ["status"; 3]);
    sleep(SYNC_SOON + SLOW_REFRESH).await;
    bed.calls().await;
    sleep(SLOW_REFRESH * 3).await;
    assert_eq!(bed.calls().await, ["status"; 3], "no network");
    bed.device(|d| d.synced = true);
    sleep(SLOW_REFRESH).await;
    assert_eq!(bed.alarm.try_recv(), by_hand);
    bed.calls().await;
    sleep(S(3600)).await;
    assert!(bed.calls().await.is_empty(), "nothing left to wait for");

    // Already right when it is turned on.
    bed.send(ClockCommand::NetworkTime(true)).await;
    assert_eq!(bed.calls().await, ["network on", "status"]);
    assert_eq!(bed.alarm.try_recv(), by_hand);
    sleep(S(3600)).await;
    assert!(bed.calls().await.is_empty());
}

#[tokio::test(start_paused = true)]
async fn an_alarm_rung_by_the_buttons_rings_again_once_the_network_sets_the_clock_back() {
    let alarm = LocalAlarm {
        id: "a".into(),
        time_s: 7 * 3600,
        days: (0..7).collect(),
        enabled: true,
        repeat: true,
        volume: None,
        url: None,
        station: None,
        shuffle: None,
    };
    let saved = Saved {
        alarms: vec![alarm],
        ..Saved::default()
    };
    let cfg = AlarmConfig {
        fallback_delay: S(30),
        catch_up_max: S(600),
        snooze: S(540),
        ring_max: S(3600),
        volume: 50,
    };
    let seven = SystemTime::UNIX_EPOCH + S(NOON.unsigned_abs() - 5 * 3600);
    let mut scheduler = Scheduler::new(saved, cfg, TimeZone::UTC);
    scheduler.on_input(AlarmInput::Boot, seven - S(300));
    let by_hand = AlarmInput::ClockSet { by_hand: true };
    let rings = AlarmAction::Ringing(true);
    assert!(scheduler.on_input(by_hand, seven + S(120)).contains(&rings));
    scheduler.on_input(AlarmInput::Stop, seven + S(120));

    let mut bed = Bed::new(|_| ());
    bed.send(ClockCommand::NetworkTime(true)).await;
    bed.calls().await;
    bed.device(|d| d.synced = true);
    let mut now = seven - S(300);
    scheduler.on_input(AlarmInput::Tick, now);
    sleep(REFRESH).await;
    now += REFRESH;
    scheduler.on_input(bed.alarm.recv().await.unwrap(), now);
    assert_eq!(scheduler.next_deadline(now), Some(seven));
    assert!(scheduler.on_input(AlarmInput::Tick, seven).contains(&rings));
}

fn links(alarm: mpsc::Sender<AlarmInput>) -> Links {
    Links {
        named: watch::channel(None).0,
        zone: watch::channel(TimeZone::UTC).1,
        alarm,
        watched: Arc::default(),
    }
}

fn posting() -> (Posts, impl Fn(Option<ClockSettings>) + Send + 'static) {
    let posts = Posts::default();
    let posted = posts.clone();
    (posts, move |s| posted.lock().unwrap().push(s))
}

#[test]
fn a_config_without_a_command_has_no_settings() {
    for command in [None, Some([].as_slice())] {
        let (posts, post) = posting();
        let links = links(mpsc::channel(1).0);
        assert!(service(command, RealtimeCpu::current(), links, post).is_none());
        assert_eq!(*posts.lock().unwrap(), [None]);
    }
}

#[test]
fn a_lost_screen_stops_the_readings_even_with_a_full_queue() {
    no_screen(None);
    let (sender, mut commands) = mpsc::channel(1);
    let window = sender.clone();
    window.try_send(ClockCommand::Watch(true)).unwrap();
    let lost = std::thread::spawn(move || no_screen(Some(sender)));
    assert_eq!(commands.blocking_recv(), Some(ClockCommand::Watch(true)));
    assert_eq!(commands.blocking_recv(), Some(ClockCommand::Watch(false)));
    lost.join().unwrap();
    drop(commands);
    no_screen(Some(window));
}

/// A command that keeps its zone in a file next to it and the arguments of its calls in
/// another, one per line.
fn script(folder: &tempfile::TempDir, body: &str) -> Vec<String> {
    let path = folder.path().join("clock");
    std::fs::write(&path, format!("cd '{}'\n{body}\n", folder.path().display())).unwrap();
    std::fs::write(folder.path().join("zone"), "UTC").unwrap();
    // Read by a shell, not run: a file just written cannot start while another test forks.
    ["sh", path.to_str().unwrap(), "--fixed"]
        .map(str::to_owned)
        .into()
}

const KEEPS: &str = r#"for a in "$@"; do echo "$a" >> calls; done
case "$2" in
status) echo "zone=$(cat zone)"; echo network_time=on; echo synced=yes ;;
zone) echo "$3" > zone ;;
*) exit 3 ;;
esac"#;

/// Ends the limit of a command that hangs at once. The clock must not stay paused: the command
/// is killed and reaped in real time, and an idle runtime jumps past every deadline until then.
async fn end_the_limit() {
    tokio::time::pause();
    tokio::time::advance(RUN_LIMIT).await;
    tokio::time::resume();
}

async fn reaches(what: &str, mut done: impl FnMut() -> bool) {
    let deadline = tokio::time::Instant::now() + S(20);
    while !done() {
        assert!(tokio::time::Instant::now() < deadline, "{what}");
        sleep(Duration::from_millis(20)).await;
    }
}

#[tokio::test]
async fn no_text_goes_through_a_shell() {
    let folder = tempfile::tempdir().unwrap();
    let command = script(&folder, KEEPS);
    let (posts, post) = posting();
    let links = links(mpsc::channel(4).0);
    let (commands, service) = service(Some(&command), RealtimeCpu::current(), links, post).unwrap();
    let name = "$(touch hacked); `touch hacked` 'a b'";
    commands.try_send(ClockCommand::Zone(name.into())).unwrap();
    drop(commands);
    service.await;
    let calls = std::fs::read_to_string(folder.path().join("calls")).unwrap();
    let expected = [
        "--fixed", "status", "--fixed", "zone", name, "--fixed", "status",
    ];
    assert_eq!(calls.lines().collect::<Vec<_>>(), expected);
    assert!(!folder.path().join("hacked").exists());
    let last = posts.lock().unwrap().last().cloned().flatten().unwrap();
    assert_eq!((last.zone.as_str(), last.failed), (name, None));
}

#[tokio::test]
async fn an_absent_command_or_one_that_hangs_fails_the_change() {
    let folder = tempfile::tempdir().unwrap();
    let command = script(&folder, KEEPS);
    let (posts, post) = posting();
    let links = links(mpsc::channel(4).0);
    let (commands, service) = service(Some(&command), RealtimeCpu::current(), links, post).unwrap();
    let task = tokio::spawn(service);
    let failed = |change: ClockChange| {
        let posts = posts.clone();
        move || {
            let last = posts.lock().unwrap().last().cloned().flatten();
            last.is_some_and(|s| s.failed.as_ref() == Some(&change) && s.zone == "UTC")
        }
    };
    reaches("no settings", || !posts.lock().unwrap().is_empty()).await;
    std::fs::remove_file(&command[1]).unwrap();
    commands
        .send(ClockCommand::NetworkTime(true))
        .await
        .unwrap();
    reaches("absent", failed(ClockChange::NetworkTime(true))).await;
    script(&folder, r#"touch "hangs-$2"; exec tail -f /dev/null"#);
    commands
        .send(ClockCommand::Zone("Asia/Tokyo".into()))
        .await
        .unwrap();
    // The change hangs, then the reading that follows it.
    for call in ["zone", "status"] {
        let hangs = folder.path().join(format!("hangs-{call}"));
        reaches("hangs", || hangs.exists()).await;
        end_the_limit().await;
    }
    reaches("given up", failed(ClockChange::Zone("Asia/Tokyo".into()))).await;
    drop(commands);
    task.await.unwrap();
}

#[tokio::test]
async fn an_alarm_rings_while_the_command_does_not_answer() {
    let folder = tempfile::tempdir().unwrap();
    let mut config = crate::tests::config("version = 1\n");
    config.paths.data_dir = folder.path().into();
    let mut tasks = JoinSet::new();
    let (named_tx, named) = watch::channel(None);
    let zones = zone::spawn(&mut tasks, named);
    let (engine, _played) = std::sync::mpsc::sync_channel(4);
    let (_server, connected) = watch::channel(None);
    let (_tell, news) = alarm::server_news();
    let link = alarm::AlarmLink {
        engine,
        status: Arc::default(),
        server: connected,
        target: watch::channel(ServerTarget::default()).1,
        news,
        zone: zones.used.clone(),
    };
    let handle = alarm::spawn(&mut tasks, &config, Mac([2, 0, 0, 0, 0, 1]), None, link);
    let command = script(&folder, KEEPS);
    let links = Links {
        named: named_tx,
        zone: zones.used.clone(),
        alarm: handle.inputs.clone(),
        watched: Arc::default(),
    };
    let (posts, post) = posting();
    let (commands, service) = service(Some(&command), RealtimeCpu::current(), links, post).unwrap();
    tasks.spawn(service);
    let utc = TimeZone::get("UTC").unwrap();
    reaches("the zone of the device", || *zones.used.borrow() == utc).await;
    reaches("settings", || !posts.lock().unwrap().is_empty()).await;

    script(&folder, "touch hangs; exec tail -f /dev/null");
    commands.send(ClockCommand::Step(LATER)).await.unwrap();
    reaches("hangs", || folder.path().join("hangs").exists()).await;
    let soon = (Timestamp::now().as_second() + 2).rem_euclid(86_400);
    let alarm = melosik_alarm::LocalAlarm {
        id: "a".into(),
        time_s: soon.try_into().unwrap(),
        days: (0..7).collect(),
        enabled: true,
        repeat: true,
        volume: None,
        url: None,
        station: None,
        shuffle: None,
    };
    let synced = AlarmInput::Synced(vec![alarm]);
    handle.inputs.send(synced).await.unwrap();
    reaches("rings", || handle.ringing.borrow().is_some()).await;
    let last = posts.lock().unwrap().last().cloned().flatten();
    assert_eq!(last.unwrap().failed, None, "the command still runs");
    tasks.abort_all();
}

/// The Clock, the night and the next alarm follow a zone asked by a screen, with a real command.
#[tokio::test]
async fn a_zone_asked_by_the_screen_moves_the_clock_the_night_and_the_alarm() {
    // Twelve hours ahead, where the night is made to be around the time it is now.
    const AHEAD: &str = "Etc/GMT-12";
    let there = Timestamp::now().to_zoned(TimeZone::get(AHEAD).unwrap());
    let hour = |by: i8| (there.hour() + by).rem_euclid(24);
    let folder = tempfile::tempdir().unwrap();
    let text = format!(
        "version = 1\n[night]\nfrom = \"{:02}:00\"\nto = \"{:02}:00\"\n",
        hour(-2),
        hour(3)
    );
    let mut config = crate::tests::config(&text);
    config.paths.data_dir = folder.path().into();
    let alarms = "version = 1\n[[alarms]]\nid = \"a\"\ntime_s = 25200\ndays = [0, 1, 2, 3, 4, 5, 6]\n\
                  enabled = true\nrepeat = true\n";
    std::fs::write(folder.path().join(alarm::FILE), alarms).unwrap();

    let mut tasks = JoinSet::new();
    let (named_tx, named) = watch::channel(None);
    let zones = zone::spawn(&mut tasks, named);
    let (engine, _played) = std::sync::mpsc::sync_channel(4);
    let (_server, connected) = watch::channel(None);
    let (_tell, news) = alarm::server_news();
    let link = alarm::AlarmLink {
        engine,
        status: Arc::default(),
        server: connected,
        target: watch::channel(ServerTarget::default()).1,
        news,
        zone: zones.used.clone(),
    };
    let handle = alarm::spawn(&mut tasks, &config, Mac([2, 0, 0, 0, 0, 1]), None, link);
    let shown = Arc::new(Mutex::new(None));
    let view = shown.clone();
    let clock = zones.clone();
    let senses = night::Senses {
        rules: watch::channel(night::rules(&config)).1,
        preview: watch::channel(None).1,
        lux: watch::channel(None).1,
        ringing: handle.ringing.clone(),
        standby: watch::channel(false).1,
        snoozed: handle.snoozed.clone(),
        battery: watch::channel(None).1,
        activity: Arc::default(),
        power: mpsc::channel(1).0,
    };
    tasks.spawn(night::run(
        senses,
        None,
        move || clock.now(),
        move |update| {
            if matches!(update, UiUpdate::Ambient(_)) {
                *view.lock().unwrap() = Some(update);
            }
        },
        |_| (),
    ));
    let command = script(&folder, KEEPS);
    let links = Links {
        named: named_tx,
        zone: zones.used.clone(),
        alarm: handle.inputs.clone(),
        watched: Arc::default(),
    };
    let (posts, post) = posting();
    let (to_clock, service) = service(Some(&command), RealtimeCpu::current(), links, post).unwrap();
    tasks.spawn(service);
    let screen = CommandQueue::new(
        mpsc::channel(1).0,
        handle.inputs.clone(),
        mpsc::channel(1).0,
        watch::channel(String::new()).0,
        Arc::new(AtomicBool::default()),
        Arc::default(),
    )
    .with_clock(Some(to_clock));

    let is_night = || {
        let shown = shown.lock().unwrap();
        matches!(*shown, Some(UiUpdate::Ambient(AmbientView::NightClock)))
    };
    let next = || handle.upcoming.borrow().clone();
    let at_seven = |zone: &TimeZone| {
        let next = next();
        next.is_some_and(|n| {
            let at = Timestamp::try_from(n.at).unwrap().to_zoned(zone.clone());
            n.at > SystemTime::now() && n.zone == *zone && (at.hour(), at.minute()) == (7, 0)
        })
    };
    let utc = TimeZone::get("UTC").unwrap();
    reaches("the zone of the device", || {
        *zones.used.borrow() == utc && at_seven(&utc) && shown.lock().unwrap().is_some()
    })
    .await;
    reaches("day", || !is_night()).await;
    reaches("settings", || !posts.lock().unwrap().is_empty()).await;

    screen
        .send(UiCommand::Clock(ClockCommand::Zone(AHEAD.into())))
        .unwrap();
    let ahead = TimeZone::get(AHEAD).unwrap();
    reaches("Clock", || zones.now().offset() == jiff::tz::offset(12)).await;
    let moved = tokio::time::Instant::now();
    reaches("night and alarm", || is_night() && at_seven(&ahead)).await;
    assert!(
        moved.elapsed() < S(15),
        "not at the next reading of the system"
    );
    let last = posts.lock().unwrap().last().cloned().flatten();
    assert_eq!(last.map(|s| s.zone), Some(AHEAD.into()));
    assert!(handle.beats.load(Relaxed) > 0);
    tasks.abort_all();
}
