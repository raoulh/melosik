use std::io;
use std::os::unix::fs::MetadataExt;
use std::sync::{Mutex, mpsc as sync_mpsc};

use jiff::civil::date;
use jiff::tz::TimeZone;
use melosik_core::{BatteryReading, BatteryState, NightNow, NightSource, PowerSource, RingSound};
use melosik_testkit::fake::FakeBacklight;
use tokio::task::{JoinHandle, yield_now};
use tokio::time::{advance, sleep};

use super::*;
use crate::battery::Tracker;
use crate::tests::{config, logged};

const S: fn(u64) -> Duration = Duration::from_secs;
const MS: fn(u64) -> Duration = Duration::from_millis;

const NIGHT: &str = "version = 1\n[backlight]\npath = \"/b\"\n[light_sensor]\npath = \"/l\"\n";
const BY_TIME: &str = "version = 1\n[backlight]\npath = \"/b\"\n";

/// Never readable; refuses its writes while `broken`.
struct Flaky {
    broken: Arc<AtomicBool>,
    tries: Arc<Mutex<Vec<u32>>>,
}

impl Backlight for Flaky {
    fn max(&self) -> u32 {
        100
    }
    fn level(&self) -> io::Result<u32> {
        Err(io::Error::other("no"))
    }
    fn set(&mut self, level: u32) -> io::Result<()> {
        self.tries.lock().unwrap().push(level);
        if self.broken.load(Relaxed) {
            Err(io::Error::other("no"))
        } else {
            Ok(())
        }
    }
}

/// Its first dim write does not return before `release`.
struct Hung {
    started: mpsc::UnboundedSender<()>,
    release: Option<sync_mpsc::Receiver<()>>,
    tries: Arc<Mutex<Vec<u32>>>,
}

impl Backlight for Hung {
    fn max(&self) -> u32 {
        100
    }
    fn level(&self) -> io::Result<u32> {
        Ok(100)
    }
    fn set(&mut self, level: u32) -> io::Result<()> {
        self.tries.lock().unwrap().push(level);
        if level < 100
            && let Some(release) = self.release.take()
        {
            self.started.send(()).unwrap();
            // Bounded: a test that fails before its release must end.
            let _ = release.recv_timeout(S(10));
        }
        Ok(())
    }
}

/// The paused clock does not move by itself while a blocking call is in flight.
async fn pass(by: Duration) {
    let end = Instant::now() + by;
    while Instant::now() < end {
        advance(MS(100)).await;
        for _ in 0..8 {
            yield_now().await;
        }
    }
}

/// The first dim write hangs past its time limit, `light` asks for the full brightness
/// meanwhile, then the driver answers again.
async fn full_after_a_hung_write(light: impl FnOnce(&Bed)) {
    let (started, mut hung) = mpsc::unbounded_channel();
    let (release, released) = sync_mpsc::channel();
    let tries = Arc::new(Mutex::new(Vec::new()));
    let backlight = Hung {
        started,
        release: Some(released),
        tries: tries.clone(),
    };
    let bed = Bed::new(at(12, 1, 23, 0), Some(Box::new(backlight)));
    hung.recv().await.unwrap();
    light(&bed);
    pass(READ_TIMEOUT + MS(1200)).await;
    assert_eq!(*tries.lock().unwrap(), [96], "the driver is still stuck");
    release.send(()).unwrap();
    sleep(MS(500)).await;
    assert_eq!(*tries.lock().unwrap(), [96, 100]);
}

struct Bed {
    rules: watch::Sender<NightRules>,
    preview: watch::Sender<Option<u8>>,
    lux: Option<watch::Sender<Option<f32>>>,
    ringing: watch::Sender<Option<Ringing>>,
    standby: watch::Sender<bool>,
    snoozed: watch::Sender<Option<SnoozeEnd>>,
    battery: watch::Sender<Option<BatteryView>>,
    presses: mpsc::Receiver<PowerPress>,
    activity: Arc<Activity>,
    posts: Arc<Mutex<Vec<(u64, AmbientView)>>>,
    told: Arc<Mutex<Vec<(u64, NightNow)>>>,
    kept: Arc<Mutex<Vec<u8>>>,
    task: JoinHandle<()>,
    start: Instant,
}

impl Bed {
    fn new(from: Zoned, backlight: Option<Box<dyn Backlight>>) -> Self {
        Self::with(NIGHT, from, backlight)
    }

    fn with(toml: &str, from: Zoned, backlight: Option<Box<dyn Backlight>>) -> Self {
        let (user, rules_rx) = watch::channel(rules(&config(toml)));
        let (preview, preview_rx) = watch::channel(None);
        let (lux, lux_rx) = watch::channel(None);
        let (ringing, ringing_rx) = watch::channel(None);
        let (standby, standby_rx) = watch::channel(false);
        let (snoozed, snoozed_rx) = watch::channel(None);
        let (battery, battery_rx) = watch::channel(None);
        let (power, presses) = mpsc::channel(4);
        let activity = Arc::new(Activity::default());
        let posts = Arc::new(Mutex::new(Vec::new()));
        let start = Instant::now();
        let seen = posts.clone();
        let told = Arc::new(Mutex::new(Vec::new()));
        let heard = told.clone();
        let kept = Arc::new(Mutex::new(Vec::new()));
        let keep = kept.clone();
        let task = tokio::spawn(run(
            Senses {
                rules: rules_rx,
                preview: preview_rx,
                lux: lux_rx,
                ringing: ringing_rx,
                standby: standby_rx,
                snoozed: snoozed_rx,
                battery: battery_rx,
                activity: activity.clone(),
                power,
            },
            backlight,
            move || &from + jiff::SignedDuration::try_from(start.elapsed()).unwrap(),
            move |update| {
                let at = start.elapsed().as_secs();
                match update {
                    UiUpdate::Ambient(view) => seen.lock().unwrap().push((at, view)),
                    UiUpdate::Night(now) => heard.lock().unwrap().push((at, now)),
                    other => panic!("{other:?}"),
                }
            },
            move |percent| keep.lock().unwrap().push(percent),
        ));
        Self {
            rules: user,
            preview,
            lux: Some(lux),
            ringing,
            standby,
            snoozed,
            battery,
            presses,
            activity,
            posts,
            told,
            kept,
            task,
            start,
        }
    }

    /// What the settings do of a choice of the user.
    fn choose(&self, change: impl FnOnce(&mut NightRules)) {
        self.rules.send_modify(change);
    }

    /// Whether it was told to be night, and by what.
    fn told(&self) -> Vec<(u64, bool, NightSource)> {
        let told = self.told.lock().unwrap();
        told.iter()
            .map(|(at, n)| (*at, n.night, n.said_by))
            .collect()
    }

    fn views(&self) -> Vec<(u64, AmbientView)> {
        self.posts.lock().unwrap().clone()
    }

    /// What the controller does of a touch while off: the presses, and the player on again.
    fn turned_on(&mut self) -> usize {
        let mut wakes = 0;
        while let Ok(press) = self.presses.try_recv() {
            assert_eq!(press, PowerPress::Wake);
            self.standby.send_replace(false);
            wakes += 1;
        }
        wakes
    }

    /// Whether the night Clock is on, for the tests without standby.
    fn posts(&self) -> Vec<(u64, bool)> {
        let night = |view| view == AmbientView::NightClock;
        self.views()
            .into_iter()
            .map(|p| (p.0, night(p.1)))
            .collect()
    }

    /// Without the first second, where the first tick and a first reading come in any order.
    fn later(&self) -> Vec<(u64, bool)> {
        self.posts().into_iter().filter(|p| p.0 > 0).collect()
    }

    fn kept(&self) -> Vec<u8> {
        self.kept.lock().unwrap().clone()
    }

    /// One reading a second, as a sensor would.
    async fn lit(&self, seconds: u64, lux: f32) {
        for _ in 0..seconds {
            self.lux.as_ref().unwrap().send_replace(Some(lux));
            sleep(S(1)).await;
        }
    }

    fn low_battery(&self, low: bool) {
        self.battery.send_replace(Some(BatteryView {
            state: BatteryState::OnBattery,
            percent: Some(if low { 20 } else { 60 }),
            low,
        }));
    }

    fn ring(&self, on: bool) {
        let sound = RingSound::Server;
        self.ringing.send_replace(on.then(|| Ringing {
            id: "a".into(),
            sound,
        }));
    }
}

fn paused() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .start_paused(true)
        .build()
        .unwrap()
}

fn paris() -> TimeZone {
    TimeZone::posix("CET-1CEST,M3.5.0,M10.5.0/3").unwrap()
}

fn at(month: i8, day: i8, hour: i8, minute: i8) -> Zoned {
    date(2026, month, day)
        .at(hour, minute, 0, 0)
        .to_zoned(paris())
        .unwrap()
}

#[test]
fn the_rules_come_from_the_config() {
    let r = rules(&config(NIGHT));
    assert_eq!((r.dark_lux, r.light_lux), (2.0, 6.0));
    assert_eq!((r.from, r.to), (22 * 60, 7 * 60));
    assert_eq!((r.min_percent, r.max_percent), (5, 20));
    assert_eq!((r.hold, r.idle), (S(30), S(60)));
    assert_eq!(r.silence, S(30), "three reads are shorter than the hold");
    assert_eq!(r.first_wait, FIRST_WAIT);
    let slow = NIGHT.to_owned() + "poll_ms = 60000\n";
    assert_eq!(rules(&config(&slow)).silence, S(180));
    let bare = rules(&config("version = 1\n"));
    assert_eq!((bare.min_percent, bare.silence), (0, S(30)));
    assert_eq!((r.mode, bare.mode), (NightMode::Room, NightMode::Hours));
    assert_eq!((r.follow, bare.follow), (true, false));
    assert_eq!((r.day(), r.night(), r.bright_lux), (100, 5, 200.0));
    assert_eq!(bare.first_wait, Duration::ZERO);
    assert_eq!(bare.low_battery_percent, FULL_PERCENT);
    let pack =
        "[battery]\nhwmon_name = \"x\"\nempty_mv = 9\nfull_mv = 10\nlow_light_percent = 30\n";
    let low = rules(&config(&format!("version = 1\n{pack}")));
    assert_eq!(low.low_battery_percent, 30);
}

#[test]
fn a_low_level_never_switches_the_screen_off() {
    assert_eq!(raw_level(255, 100), 255);
    assert_eq!(raw_level(255, 5), 13);
    assert_eq!(raw_level(7, 1), 1);
    assert_eq!(raw_level(7, 0), 0);
    assert_eq!(raw_level(u32::MAX, 100), u32::MAX);
}

#[test]
fn a_level_read_is_never_taken_for_a_brighter_one() {
    for (max, raw, percent) in [
        (255, 0, 0),
        (255, 13, 5),
        (255, 12, 4),
        (255, 255, 100),
        (7, 6, 85),
        (100, 300, 100),
        (0, 0, 0),
        (u32::MAX, u32::MAX, 100),
    ] {
        assert_eq!(percent_of(max, raw), percent, "{raw} of {max}");
    }
}

/// Feeds `levels` one after the other, each written before the next.
async fn keep_all(dir: &Path, levels: &[u8]) {
    let (level, rx) = watch::channel(None);
    tokio::join!(keep_level(dir, rx), async move {
        for percent in levels {
            level.send_replace(Some(*percent));
            sleep(S(1)).await;
        }
    });
}

#[test]
fn the_level_kept_is_one_line_written_only_when_it_changes() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("backlight");
    let inode = || fs::metadata(&file).unwrap().ino();
    paused().block_on(async {
        keep_all(dir.path(), &[100, 5]).await;
        assert_eq!(fs::read_to_string(&file).unwrap(), "5\n");
        let before = inode();
        keep_all(dir.path(), &[5, 5]).await;
        assert_eq!(inode(), before, "not written again");
        fs::write(&file, "1").unwrap();
        keep_all(dir.path(), &[100]).await;
        assert_eq!(fs::read_to_string(&file).unwrap(), "100\n");
    });
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1, "no leftover");
}

#[test]
fn a_data_folder_that_refuses_the_level_is_one_warning() {
    let dir = tempfile::tempdir().unwrap();
    // Not permissions: root passes them, and the tests may run as root.
    let not_a_folder = dir.path().join("data");
    fs::write(&not_a_folder, "").unwrap();
    let ((), log) = logged(|| paused().block_on(keep_all(&not_a_folder, &[5, 100, 5])));
    let warnings = log.matches("not kept for the next start").count();
    assert_eq!(warnings, 1, "{log}");
}

#[tokio::test(start_paused = true)]
async fn a_start_at_night_never_goes_above_the_level_it_finds() {
    let light = FakeBacklight::new(100).at(30);
    let bed = Bed::new(at(12, 1, 23, 0), Some(Box::new(light.clone())));
    sleep(S(3) - MS(1)).await;
    assert!(light.levels().is_empty(), "nothing has decided yet");
    assert_eq!(bed.posts(), [(0, true)], "the night Clock meanwhile");
    sleep(S(5)).await;
    assert_eq!(light.levels(), [26, 22, 18, 14, 10, 6, 5]);
    assert_eq!(bed.posts(), [(0, true)]);
    assert_eq!(bed.kept(), [5]);
}

#[tokio::test(start_paused = true)]
async fn a_start_by_day_from_a_dark_screen_takes_two_seconds() {
    let light = FakeBacklight::new(255);
    let bed = Bed::with(BY_TIME, at(12, 1, 12, 0), Some(Box::new(light.clone())));
    sleep(MS(1850)).await;
    assert!(bed.kept().is_empty(), "not during the fade");
    sleep(MS(100)).await;
    let levels = light.levels();
    assert_eq!((levels[0], levels[19..].to_vec()), (13, vec![255]));
    assert!(levels.windows(2).all(|w| w[0] < w[1] && w[1] - w[0] <= 13));
    assert_eq!(bed.posts(), [(0, false)]);
    assert_eq!(bed.kept(), [100]);
}

#[tokio::test(start_paused = true)]
async fn a_start_at_the_right_level_writes_nothing() {
    for (hour, raw, percent) in [(12, 255, 100), (23, 13, 5)] {
        let light = FakeBacklight::new(255).at(raw);
        let bed = Bed::with(BY_TIME, at(12, 1, hour, 0), Some(Box::new(light.clone())));
        sleep(S(30)).await;
        assert_eq!((light.levels(), bed.kept()), (Vec::new(), vec![percent]));
    }
}

#[tokio::test(start_paused = true)]
async fn a_level_changed_by_another_program_at_start_is_put_back() {
    // Found right by day, and faded to by night.
    for (start, from, wanted) in [(255, at(12, 1, 12, 0), 255), (255, at(12, 1, 23, 0), 13)] {
        let backlight = FakeBacklight::new(255).at(start);
        let mut other = backlight.clone();
        let _bed = Bed::with(BY_TIME, from, Some(Box::new(backlight.clone())));
        sleep(MS(2100)).await;
        for level in [100, 101] {
            other.set(level).unwrap();
            sleep(S(1)).await;
            assert_eq!(backlight.levels().last(), Some(&wanted), "{level}");
        }
        let writes = backlight.levels().len();
        sleep(S(2)).await;
        assert_eq!(backlight.levels().len(), writes, "nothing to correct");
        other.set(100).unwrap();
        sleep(S(60)).await;
        assert_eq!(backlight.levels().last(), Some(&100), "read no more");
    }
}

#[tokio::test(start_paused = true)]
async fn a_level_changed_while_the_screen_fades_ends_right() {
    let backlight = FakeBacklight::new(255).at(0);
    let mut other = backlight.clone();
    let _bed = Bed::with(BY_TIME, at(12, 1, 12, 0), Some(Box::new(backlight.clone())));
    sleep(MS(1950)).await;
    other.set(20).unwrap();
    sleep(S(2)).await;
    assert_eq!(backlight.levels().last(), Some(&255));
}

#[tokio::test(start_paused = true)]
async fn the_first_reading_does_not_wait_for_the_hold_time() {
    let light = FakeBacklight::new(100).at(50);
    let bed = Bed::new(at(12, 1, 12, 0), Some(Box::new(light.clone())));
    sleep(S(1)).await;
    bed.lit(1, 0.0).await;
    assert_eq!(bed.later(), [(1, true)], "a dark room at noon");
    assert_eq!(light.levels()[0], 46);
}

#[tokio::test(start_paused = true)]
async fn a_touch_right_after_the_start_lights_the_screen_at_once() {
    let light = FakeBacklight::new(100).at(5);
    let bed = Bed::new(at(12, 1, 23, 0), Some(Box::new(light.clone())));
    sleep(S(1)).await;
    assert!(bed.activity.touched());
    sleep(S(30)).await;
    assert_eq!(light.levels(), [100]);
    assert_eq!(bed.later(), [(1, false)]);
    assert!(
        bed.kept().is_empty(),
        "a touch is not the level of the night"
    );
}

#[test]
fn a_backlight_that_cannot_be_read_goes_straight_to_its_level() {
    let ((), log) = logged(|| {
        paused().block_on(async {
            let tries = Arc::new(Mutex::new(Vec::new()));
            let light = Flaky {
                broken: Arc::default(),
                tries: tries.clone(),
            };
            let _bed = Bed::with(BY_TIME, at(12, 1, 23, 0), Some(Box::new(light)));
            sleep(S(10)).await;
            assert_eq!(*tries.lock().unwrap(), [5]);
        });
    });
    assert_eq!(log.matches("level at start unknown").count(), 1, "{log}");
}

#[test]
fn the_first_frame_follows_the_time() {
    let rules = rules(&config(NIGHT));
    for (hour, asleep) in [(12, false), (23, true)] {
        let UiUpdate::Ambient(view) = first(&rules, &at(12, 1, hour, 0)) else {
            panic!("not the ambient");
        };
        assert_eq!(view == AmbientView::NightClock, asleep, "{hour}:00");
    }
}

#[tokio::test(start_paused = true)]
async fn the_screen_dims_by_steps_and_a_touch_lights_it_at_once() {
    let light = FakeBacklight::new(100).at(100);
    let bed = Bed::new(at(12, 1, 23, 0), Some(Box::new(light.clone())));
    sleep(S(3) + MS(250)).await;
    assert_eq!(light.levels(), [96, 92, 88], "10 steps a second");
    sleep(S(5)).await;
    let dimmed = light.levels();
    assert_eq!(dimmed.last(), Some(&5));
    assert!(dimmed.windows(2).all(|w| w[0] - w[1] <= 4), "{dimmed:?}");
    sleep(S(3600)).await;
    assert_eq!(
        light.levels(),
        dimmed,
        "nothing is written during the night"
    );

    assert!(bed.activity.touched(), "this one only wakes");
    sleep(MS(1)).await;
    assert_eq!(light.levels()[dimmed.len()..], [100]);
    assert!(!bed.activity.touched(), "the next one is a touch");
    assert!(!bed.posts().last().unwrap().1);
    sleep(S(70)).await;
    assert!(bed.posts().last().unwrap().1, "and back");
    assert_eq!(bed.kept(), [5], "once, whatever happens during the night");
}

#[tokio::test(start_paused = true)]
async fn an_alarm_lights_the_screen_at_once_then_the_night_is_back() {
    let light = FakeBacklight::new(100).at(100);
    let bed = Bed::new(at(12, 1, 23, 0), Some(Box::new(light.clone())));
    sleep(S(3) + MS(50)).await;
    let fading = light.levels().len();
    bed.ring(true);
    sleep(MS(1)).await;
    assert_eq!(light.levels()[fading..], [100], "even during the fade");
    assert!(!bed.activity.touched(), "Snooze works at the first touch");
    sleep(S(600)).await;
    assert_eq!(light.levels().len(), fading + 1);
    assert!(bed.kept().is_empty(), "the level of a ring is not kept");
    bed.ring(false);
    bed.activity.touched();
    sleep(S(5)).await;
    assert_eq!(light.levels().last(), Some(&5));
    assert_eq!(bed.posts(), [(0, true)], "the night Clock never left");
    assert_eq!(bed.kept(), [5]);
}

#[tokio::test(start_paused = true)]
async fn the_light_wins_over_the_time_until_the_sensor_stops() {
    let light = FakeBacklight::new(100);
    let mut bed = Bed::new(at(12, 1, 23, 0), Some(Box::new(light.clone())));
    bed.lit(120, 80.0).await;
    assert_eq!(light.levels().last(), Some(&81), "not a bright room");
    assert_eq!(bed.posts().last(), Some(&(0, false)), "a lit room at 23:00");
    assert!(bed.later().is_empty());
    bed.lit(60, 0.0).await;
    assert_eq!(bed.later(), [(150, true)], "dark for the hold time");
    bed.lit(20, 4.0).await;
    assert_eq!(light.levels().last(), Some(&19), "a little more light");
    let dark = light.levels().len();
    bed.lit(60, 80.0).await;
    assert_eq!(bed.later(), [(150, true), (230, false)]);
    let up = &light.levels()[dark..];
    assert_eq!(up[0], 20, "the night Clock stops there");
    assert_eq!(up.last(), Some(&81));
    assert!(up.windows(2).all(|w| w[1] - w[0] <= 5), "{up:?}");
    bed.lux = None;
    sleep(S(60)).await;
    assert_eq!(bed.posts().last(), Some(&(289, true)), "the time decides");
    assert!(!bed.task.is_finished());
    assert_eq!(
        bed.told(),
        [
            (0, false, NightSource::Room),
            (150, true, NightSource::Room),
            (230, false, NightSource::Room),
            (289, true, NightSource::Hours),
        ]
    );
    assert_eq!(bed.kept(), [81, 5, 81, 5], "not the level of each reading");
}

#[tokio::test(start_paused = true)]
async fn without_a_backlight_only_the_screen_changes() {
    let bed = Bed::new(at(12, 1, 23, 0), None);
    sleep(S(61)).await;
    assert_eq!(bed.posts(), [(0, true)]);
    assert!(bed.activity.touched());
    sleep(MS(1)).await;
    assert_eq!(bed.posts(), [(0, true), (61, false)]);
    assert!(bed.kept().is_empty());
}

#[tokio::test(start_paused = true)]
async fn the_window_follows_the_local_time_across_a_clock_change() {
    for (day, hours) in [
        (at(3, 28, 23, 0), 7),
        (at(3, 27, 23, 0), 8),
        (at(10, 24, 23, 0), 9),
    ] {
        let bed = Bed::new(day.clone(), None);
        sleep(S(10 * 3600)).await;
        assert_eq!(bed.posts(), [(0, true), (hours * 3600, false)], "{day}");
        bed.task.abort();
    }
}

#[tokio::test(start_paused = true)]
async fn a_backlight_that_refuses_is_tried_again_but_not_in_a_loop() {
    let broken = Arc::new(AtomicBool::new(true));
    let tries = Arc::new(Mutex::new(Vec::new()));
    let light = Flaky {
        broken: broken.clone(),
        tries: tries.clone(),
    };
    let bed = Bed::new(at(12, 1, 23, 0), Some(Box::new(light)));
    bed.activity.touched();
    sleep(S(2) + MS(100)).await;
    assert_eq!(*tries.lock().unwrap(), [100; 5], "every 500 ms");
    broken.store(false, Relaxed);
    sleep(S(57)).await;
    assert_eq!(*tries.lock().unwrap(), [100; 6], "then once");
    broken.store(true, Relaxed);
    sleep(S(12)).await;
    assert_eq!(
        tries.lock().unwrap()[6..],
        [96, 5, 5],
        "a dim level, every 5 s"
    );
    assert_eq!(bed.start.elapsed(), S(71) + MS(100));
}

#[test]
fn full_brightness_refused_once_is_written_500_ms_later() {
    let ((), log) = logged(|| {
        paused().block_on(async {
            let broken = Arc::new(AtomicBool::new(true));
            let tries = Arc::new(Mutex::new(Vec::new()));
            let light = Flaky {
                broken: broken.clone(),
                tries: tries.clone(),
            };
            let bed = Bed::new(at(12, 1, 12, 0), Some(Box::new(light)));
            bed.activity.touched();
            sleep(MS(499)).await;
            assert_eq!(*tries.lock().unwrap(), [100]);
            broken.store(false, Relaxed);
            sleep(MS(2)).await;
            assert_eq!(*tries.lock().unwrap(), [100, 100]);
            sleep(S(60)).await;
            assert_eq!(tries.lock().unwrap().len(), 2);
        });
    });
    assert_eq!(log.matches("backlight: no").count(), 1, "{log}");
}

#[tokio::test(start_paused = true)]
async fn an_alarm_during_a_hung_write_lights_the_screen_when_the_driver_is_back() {
    full_after_a_hung_write(|bed| bed.ring(true)).await;
}

#[tokio::test(start_paused = true)]
async fn a_touch_during_a_hung_write_lights_the_screen_when_the_driver_is_back() {
    full_after_a_hung_write(|bed| {
        bed.activity.touched();
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn standby_shows_the_day_clock_by_day_without_a_level_of_its_own() {
    use AmbientView::{Awake, OffDay};
    let light = FakeBacklight::new(100).at(100);
    let mut bed = Bed::with(BY_TIME, at(12, 1, 12, 0), Some(Box::new(light.clone())));
    sleep(S(10)).await;
    bed.standby.send_replace(true);
    sleep(S(10)).await;
    assert!(bed.activity.touched(), "it only turns the player on");
    sleep(MS(1)).await;
    assert_eq!(bed.turned_on(), 1);
    sleep(S(90)).await;
    assert!(!bed.activity.touched());
    sleep(S(5)).await;
    assert_eq!(bed.turned_on(), 0, "it is on");
    assert_eq!(bed.views(), [(0, Awake), (10, OffDay), (20, Awake)]);
    assert_eq!(light.level().unwrap(), 100);
    assert_eq!(light.levels(), [0; 0], "standby adds no level of its own");
}

#[tokio::test(start_paused = true)]
async fn standby_follows_the_start_and_the_end_of_the_night() {
    use AmbientView::{Awake, OffDay, OffNight};
    let light = FakeBacklight::new(100).at(100);
    let bed = Bed::with(BY_TIME, at(12, 1, 21, 59), Some(Box::new(light.clone())));
    sleep(S(10)).await;
    bed.standby.send_replace(true);
    sleep(S(110)).await;
    assert_eq!(bed.views(), [(0, Awake), (10, OffDay), (60, OffNight)]);
    assert_eq!(light.level().unwrap(), 5);
    sleep(S(9 * 3600)).await;
    assert_eq!(bed.views()[3..], [(9 * 3600 + 60, OffDay)]);
    assert_eq!(light.level().unwrap(), 100);
    assert_eq!(
        bed.kept(),
        [100, 5, 100],
        "at the start, then at the changes only"
    );
}

#[tokio::test(start_paused = true)]
async fn at_night_the_first_touch_in_standby_only_shows_the_day_clock() {
    use AmbientView::{Awake, NightClock, OffNight};
    let light = FakeBacklight::new(100).at(5);
    let mut bed = Bed::with(BY_TIME, at(12, 1, 23, 0), Some(Box::new(light.clone())));
    bed.standby.send_replace(true);
    sleep(S(10)).await;
    assert_eq!(bed.views(), [(0, OffNight)]);
    assert!(bed.activity.touched(), "spent on turning the player on");
    sleep(MS(1)).await;
    assert_eq!(bed.turned_on(), 1);
    sleep(MS(999)).await;
    assert_eq!(light.level().unwrap(), 100);
    assert!(!bed.activity.touched());
    sleep(S(70)).await;
    assert_eq!(bed.views()[1..], [(10, Awake), (71, NightClock)]);
}

#[tokio::test(start_paused = true)]
async fn an_alarm_lights_the_screen_in_standby_and_standby_comes_back() {
    let light = FakeBacklight::new(100).at(5);
    let bed = Bed::with(BY_TIME, at(12, 1, 23, 0), Some(Box::new(light.clone())));
    bed.standby.send_replace(true);
    sleep(S(10)).await;
    bed.ring(true);
    sleep(S(1)).await;
    assert_eq!(light.level().unwrap(), 100);
    bed.ring(false);
    sleep(S(10)).await;
    assert_eq!(light.level().unwrap(), 5);
    assert_eq!(bed.views(), [(0, AmbientView::OffNight)]);
}

#[tokio::test(start_paused = true)]
async fn a_touch_during_a_snooze_leaves_the_player_off() {
    use AmbientView::{Awake, DayClock, OffDay};
    let mut bed = Bed::with(BY_TIME, at(12, 1, 12, 0), None);
    bed.snoozed.send_replace(Some(SnoozeEnd {
        hour: 12,
        minute: 9,
    }));
    bed.standby.send_replace(true);
    sleep(S(10)).await;
    assert!(!bed.activity.touched(), "a touch acts at once");
    sleep(S(5)).await;
    assert_eq!(bed.turned_on(), 0, "LMS would end the alarm");
    bed.snoozed.send_replace(None);
    sleep(S(5)).await;
    let views = bed.views();
    assert_eq!(
        views[views.len() - 3..],
        [(0, DayClock), (10, Awake), (15, OffDay)]
    );
}

#[tokio::test(start_paused = true)]
async fn a_touch_as_the_alarm_starts_turns_nothing_on() {
    let mut bed = Bed::with(BY_TIME, at(12, 1, 12, 0), None);
    bed.standby.send_replace(true);
    sleep(S(10)).await;
    bed.activity.touched();
    bed.ring(true);
    sleep(S(1)).await;
    assert_eq!(bed.turned_on(), 0);
}

#[tokio::test(start_paused = true)]
async fn neither_the_button_nor_a_device_without_a_screen_wakes_by_a_touch() {
    let mut bed = Bed::with(BY_TIME, at(12, 1, 12, 0), None);
    bed.standby.send_replace(true);
    sleep(S(10)).await;
    bed.activity.button(true);
    sleep(S(1)).await;
    assert_eq!(bed.turned_on(), 0, "it asks for the power itself");
    bed.activity.no_screen();
    assert!(!bed.activity.touched());
    sleep(S(1)).await;
    assert_eq!(bed.turned_on(), 0);
}

#[tokio::test(start_paused = true)]
async fn a_touch_the_controller_cannot_take_leaves_the_player_off() {
    let mut bed = Bed::with(BY_TIME, at(12, 1, 12, 0), None);
    bed.standby.send_replace(true);
    sleep(S(10)).await;
    for _ in 0..6 {
        bed.activity.touched();
        sleep(S(1)).await;
    }
    assert_eq!(bed.turned_on(), 4);
}

#[tokio::test(start_paused = true)]
async fn a_controller_gone_leaves_standby_as_it_was() {
    let bed = Bed::with(BY_TIME, at(12, 1, 12, 0), None);
    bed.standby.send_replace(true);
    sleep(S(5)).await;
    let Bed {
        standby,
        posts,
        task,
        ..
    } = bed;
    drop(standby);
    sleep(S(5)).await;
    let last = *posts.lock().unwrap().last().unwrap();
    assert_eq!(last, (0, AmbientView::OffDay));
    assert!(!task.is_finished());
}

#[tokio::test(start_paused = true)]
async fn the_levels_of_the_user_count_at_once_and_are_kept() {
    let light = FakeBacklight::new(100).at(5);
    let bed = Bed::with(BY_TIME, at(12, 1, 23, 0), Some(Box::new(light.clone())));
    sleep(S(5)).await;
    bed.choose(|r| r.night_percent = 12);
    sleep(S(5)).await;
    assert_eq!(light.levels(), [10, 12]);
    assert_eq!(bed.kept(), [5, 12]);
    bed.activity.touched();
    sleep(S(1)).await;
    bed.choose(|r| r.day_percent = 60);
    sleep(S(1)).await;
    assert_eq!(light.level().unwrap(), 60, "the page in use");
    bed.choose(|r| r.night_percent = 8);
    sleep(S(1)).await;
    assert_eq!(light.level().unwrap(), 60);
    assert_eq!(
        bed.kept(),
        [5, 12, 12, 8],
        "a start at night lights the night level, whatever page is in use now"
    );
    sleep(S(70)).await;
    assert_eq!(light.level().unwrap(), 8);
    bed.choose(|r| r.idle = S(90));
    sleep(S(5)).await;
    assert_eq!(bed.kept().len(), 4, "no level was chosen");
}

#[tokio::test(start_paused = true)]
async fn the_mode_of_the_user_counts_at_once_and_spares_the_page_in_use() {
    use AmbientView::{Awake, NightClock};
    let light = FakeBacklight::new(100).at(100);
    let bed = Bed::with(BY_TIME, at(12, 1, 12, 0), Some(Box::new(light.clone())));
    sleep(S(5)).await;
    bed.activity.touched();
    sleep(S(1)).await;
    bed.choose(|r| r.mode = NightMode::Always);
    sleep(S(50)).await;
    assert_eq!(bed.views(), [(0, Awake)]);
    assert_eq!(light.level().unwrap(), 100);
    assert_eq!(bed.kept(), [100]);
    sleep(S(20)).await;
    assert_eq!(bed.views()[1..], [(65, NightClock)]);
    assert_eq!(light.level().unwrap(), 5);
    bed.choose(|r| r.mode = NightMode::Never);
    sleep(S(5)).await;
    assert_eq!(bed.views()[2..], [(76, Awake)]);
    assert_eq!(bed.kept(), [100, 5, 100]);
    assert_eq!(
        bed.told(),
        [
            (0, false, NightSource::Hours),
            (6, true, NightSource::Mode),
            (76, false, NightSource::Mode),
        ]
    );
}

#[tokio::test(start_paused = true)]
async fn a_preview_shows_at_once_and_is_never_kept() {
    let light = FakeBacklight::new(100).at(100);
    let bed = Bed::with(BY_TIME, at(12, 1, 12, 0), Some(Box::new(light.clone())));
    sleep(S(5)).await;
    for percent in [50, 40, 7] {
        bed.preview.send_replace(Some(percent));
    }
    sleep(MS(1)).await;
    assert_eq!(light.levels(), [7], "the last one of a burst");
    bed.preview.send_replace(None);
    sleep(S(3)).await;
    assert_eq!(light.level().unwrap(), 100);
    bed.preview.send_replace(Some(7));
    sleep(S(9)).await;
    assert_eq!(light.level().unwrap(), 7);
    sleep(S(5)).await;
    assert_eq!(light.level().unwrap(), 100, "its end was lost");
    assert_eq!(bed.kept(), [100]);
}

#[tokio::test(start_paused = true)]
async fn an_alarm_ends_a_preview_for_good() {
    let light = FakeBacklight::new(100).at(100);
    let bed = Bed::with(BY_TIME, at(12, 1, 12, 0), Some(Box::new(light.clone())));
    bed.choose(|r| r.day_percent = 60);
    sleep(S(5)).await;
    bed.preview.send_replace(Some(7));
    sleep(MS(1)).await;
    bed.ring(true);
    sleep(MS(1)).await;
    assert_eq!(light.level().unwrap(), 100);
    bed.preview.send_replace(Some(7));
    sleep(S(1)).await;
    assert_eq!(light.level().unwrap(), 100, "nor one that comes later");
    bed.ring(false);
    sleep(S(3)).await;
    assert_eq!(light.level().unwrap(), 60);
}

#[tokio::test(start_paused = true)]
async fn the_light_of_the_room_moves_the_level_and_not_the_one_kept() {
    let light = FakeBacklight::new(100).at(100);
    let bed = Bed::new(at(12, 1, 12, 0), Some(Box::new(light.clone())));
    bed.lit(10, 200.0).await;
    assert!(light.levels().is_empty());
    bed.lit(20, 20.0).await;
    assert_eq!(light.level().unwrap(), 53);
    assert_eq!(bed.kept(), [100]);
    bed.choose(|r| r.day_percent = 90);
    bed.lit(5, 20.0).await;
    assert_eq!(light.level().unwrap(), 48);
    assert_eq!(bed.kept(), [100, 48], "chosen by the user");
}

#[tokio::test(start_paused = true)]
async fn a_low_battery_dims_the_page_by_steps_until_it_is_over() {
    let light = FakeBacklight::new(100).at(100);
    let bed = Bed::new(at(12, 1, 12, 0), Some(Box::new(light.clone())));
    bed.choose(|r| r.low_battery_percent = 50);
    bed.activity.touched();
    bed.lit(6, 200.0).await;
    bed.low_battery(false);
    bed.lit(2, 200.0).await;
    assert!(light.levels().is_empty());
    bed.low_battery(true);
    bed.lit(3, 200.0).await;
    assert_eq!(light.levels()[..2], [96, 92]);
    assert_eq!(light.level().unwrap(), 50);
    bed.ring(true);
    sleep(S(1)).await;
    assert_eq!(light.level().unwrap(), 100);
    bed.ring(false);
    bed.lit(6, 200.0).await;
    assert_eq!(light.level().unwrap(), 50);
    bed.low_battery(false);
    bed.lit(3, 200.0).await;
    assert_eq!(light.level().unwrap(), 100);
}

#[tokio::test(start_paused = true)]
async fn a_gauge_lost_on_a_low_battery_neither_moves_the_light_nor_the_level_kept() {
    let light = FakeBacklight::new(100).at(100);
    let bed = Bed::new(at(12, 1, 12, 0), Some(Box::new(light.clone())));
    bed.choose(|r| r.low_battery_percent = 50);
    bed.lit(6, 200.0).await;
    let low = BatteryReading {
        voltage_mv: 9_600,
        current_ma: Some(-178),
        source: PowerSource::Battery,
        percent: 15,
    };
    let mut gauge = Tracker::new(20);
    // The first two confirm the first state and count for one.
    for _ in 0..4 {
        gauge.answered(&low);
    }
    bed.battery.send_replace(gauge.view());
    bed.lit(3, 200.0).await;
    assert_eq!(light.level().unwrap(), 50);
    let (moves, kept) = (light.levels(), bed.kept());
    assert_eq!(kept, [100]);

    for _ in 0..3 {
        gauge.failed();
    }
    assert_eq!(gauge.view().unwrap().state, BatteryState::NotResponding);
    bed.battery.send_replace(gauge.view());
    bed.lit(30, 200.0).await;
    assert_eq!(light.levels(), moves, "lost");
    assert_eq!(bed.kept(), kept, "lost");
    for _ in 0..3 {
        gauge.answered(&low);
        bed.battery.send_replace(gauge.view());
        bed.lit(10, 200.0).await;
        assert_eq!(light.levels(), moves, "back");
    }
    assert_eq!(bed.kept(), kept, "back");
}

#[tokio::test(start_paused = true)]
async fn a_device_without_a_battery_keeps_its_night() {
    let bed = Bed::with(BY_TIME, at(12, 1, 21, 59), None);
    let Bed {
        battery,
        posts,
        task,
        ..
    } = bed;
    drop(battery);
    sleep(S(70)).await;
    let last = *posts.lock().unwrap().last().unwrap();
    assert_eq!(last, (60, AmbientView::NightClock));
    assert!(!task.is_finished());
}

#[tokio::test(start_paused = true)]
async fn settings_that_are_gone_leave_their_last_rules() {
    let bed = Bed::with(BY_TIME, at(12, 1, 21, 59), None);
    let Bed {
        rules,
        preview,
        posts,
        task,
        ..
    } = bed;
    drop((rules, preview));
    sleep(S(70)).await;
    let last = *posts.lock().unwrap().last().unwrap();
    assert_eq!(last, (60, AmbientView::NightClock));
    assert!(!task.is_finished());
}
