use std::io;
use std::sync::Mutex;

use jiff::civil::date;
use jiff::tz::TimeZone;
use melosik_testkit::fake::FakeBacklight;
use tokio::task::JoinHandle;
use tokio::time::sleep;

use super::*;
use crate::tests::config;

const S: fn(u64) -> Duration = Duration::from_secs;
const MS: fn(u64) -> Duration = Duration::from_millis;

const NIGHT: &str = "version = 1\n[backlight]\npath = \"/b\"\n[light_sensor]\npath = \"/l\"\n";

/// Refuses its writes while `broken`.
struct Flaky {
    broken: Arc<AtomicBool>,
    tries: Arc<Mutex<Vec<u32>>>,
}

impl Backlight for Flaky {
    fn max(&self) -> u32 {
        100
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

struct Bed {
    lux: Option<watch::Sender<Option<f32>>>,
    ringing: watch::Sender<Option<String>>,
    activity: Arc<Activity>,
    posts: Arc<Mutex<Vec<(u64, bool)>>>,
    task: JoinHandle<()>,
    start: Instant,
}

impl Bed {
    fn new(from: Zoned, backlight: Option<Box<dyn Backlight>>) -> Self {
        let (lux, lux_rx) = watch::channel(None);
        let (ringing, ringing_rx) = watch::channel(None);
        let activity = Arc::new(Activity::default());
        let posts = Arc::new(Mutex::new(Vec::new()));
        let start = Instant::now();
        let seen = posts.clone();
        let task = tokio::spawn(run(
            rules(&config(NIGHT)),
            Senses {
                lux: lux_rx,
                ringing: ringing_rx,
                activity: activity.clone(),
            },
            backlight,
            move || &from + jiff::SignedDuration::try_from(start.elapsed()).unwrap(),
            move |update| {
                let UiUpdate::Ambient(view) = update else {
                    panic!("{update:?}");
                };
                let at = start.elapsed().as_secs();
                seen.lock().unwrap().push((at, view.asleep));
            },
        ));
        Self {
            lux: Some(lux),
            ringing,
            activity,
            posts,
            task,
            start,
        }
    }

    fn posts(&self) -> Vec<(u64, bool)> {
        self.posts.lock().unwrap().clone()
    }

    /// One reading a second, as a sensor would.
    async fn lit(&self, seconds: u64, lux: f32) {
        for _ in 0..seconds {
            self.lux.as_ref().unwrap().send_replace(Some(lux));
            sleep(S(1)).await;
        }
    }

    fn ring(&self, on: bool) {
        self.ringing.send_replace(on.then(|| "a".to_owned()));
    }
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
    let slow = NIGHT.to_owned() + "poll_ms = 60000\n";
    assert_eq!(rules(&config(&slow)).silence, S(180));
    let bare = rules(&config("version = 1\n"));
    assert_eq!((bare.min_percent, bare.silence), (0, S(30)));
}

#[test]
fn a_low_level_never_switches_the_screen_off() {
    assert_eq!(raw_level(255, 100), 255);
    assert_eq!(raw_level(255, 5), 13);
    assert_eq!(raw_level(7, 1), 1);
    assert_eq!(raw_level(7, 0), 0);
    assert_eq!(raw_level(u32::MAX, 100), u32::MAX);
}

#[tokio::test(start_paused = true)]
async fn the_screen_dims_by_steps_and_a_touch_lights_it_at_once() {
    let light = FakeBacklight::new(100);
    let bed = Bed::new(at(12, 1, 23, 0), Some(Box::new(light.clone())));
    sleep(S(59)).await;
    assert_eq!(light.levels(), [100], "one write for the day");
    assert!(!bed.activity.touched(), "lit: a touch is a touch");
    sleep(S(59)).await;
    assert_eq!(bed.posts(), []);
    sleep(S(1) + MS(250)).await;
    assert_eq!(bed.posts().len(), 1);
    assert_eq!(light.levels(), [100, 96, 92, 88], "10 steps a second");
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
}

#[tokio::test(start_paused = true)]
async fn an_alarm_lights_the_screen_at_once_then_the_night_is_back() {
    let light = FakeBacklight::new(100);
    let bed = Bed::new(at(12, 1, 23, 0), Some(Box::new(light.clone())));
    sleep(S(62) + MS(50)).await;
    let fading = light.levels().len();
    bed.ring(true);
    sleep(MS(1)).await;
    assert_eq!(light.levels()[fading..], [100], "even during the fade");
    assert!(!bed.activity.touched(), "Snooze works at the first touch");
    sleep(S(600)).await;
    assert_eq!(light.levels().len(), fading + 1);
    bed.ring(false);
    bed.activity.touched();
    sleep(S(5)).await;
    assert_eq!(light.levels().last(), Some(&5));
    assert_eq!(bed.posts(), [(60, true)], "the night Clock never left");
}

#[tokio::test(start_paused = true)]
async fn the_light_wins_over_the_time_until_the_sensor_stops() {
    let light = FakeBacklight::new(100);
    let mut bed = Bed::new(at(12, 1, 23, 0), Some(Box::new(light.clone())));
    bed.lit(120, 80.0).await;
    assert_eq!(bed.posts(), [], "a lit room at 23:00");
    bed.lit(60, 0.0).await;
    assert_eq!(bed.posts(), [(150, true)], "dark for the hold time");
    bed.lit(20, 2.0).await;
    assert_eq!(light.levels().last(), Some(&10), "a little more light");
    bed.lit(60, 80.0).await;
    assert_eq!(bed.posts(), [(150, true), (230, false)]);
    bed.lux = None;
    sleep(S(60)).await;
    assert_eq!(bed.posts().last(), Some(&(289, true)), "the time decides");
    assert!(!bed.task.is_finished());
}

#[tokio::test(start_paused = true)]
async fn without_a_backlight_only_the_screen_changes() {
    let bed = Bed::new(at(12, 1, 23, 0), None);
    sleep(S(61)).await;
    assert_eq!(bed.posts(), [(60, true)]);
    assert!(bed.activity.touched());
    sleep(MS(1)).await;
    assert_eq!(bed.posts(), [(60, true), (61, false)]);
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
        assert_eq!(bed.posts(), [(60, true), (hours * 3600, false)], "{day}");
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
    let bed = Bed::new(at(12, 1, 12, 0), Some(Box::new(light)));
    sleep(S(12)).await;
    assert_eq!(*tries.lock().unwrap(), [100, 100, 100], "every 5 s");
    broken.store(false, Relaxed);
    sleep(S(60)).await;
    assert_eq!(tries.lock().unwrap().len(), 4, "then once");
    assert_eq!(bed.start.elapsed(), S(72));
}
