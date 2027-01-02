//! One image serves radios built with or without a battery, a light sensor and a Snooze button,
//! all on the config of the board.

use jiff::civil::date;
use jiff::tz::TimeZone;
use melosik_alarm::AlarmInput;
use melosik_core::{BatteryState, BatteryView, IdleDelay, NightMode, RingSound, Ringing, UiUpdate};
use melosik_testkit::fake::FakeInput;
use tokio::sync::mpsc;

use super::*;
use crate::night::Activity;
use crate::standby::{self, Parts};
use crate::{battery, settings};

const DEVICES: &str = include_str!("enclosure-a-devices.toml");
/// `min_percent` of the board, of a maximum of 255, rounded up as the backlight does.
const DIM: u32 = 21;
const BRIGHT: u32 = 255;

#[derive(Clone, Copy, Debug)]
struct Built {
    battery: bool,
    light: bool,
    snooze: bool,
}

#[derive(Debug)]
struct Seen {
    /// What the buttons told an alarm that rings.
    alarm: Vec<AlarmInput>,
    mode: NightMode,
    /// Five minutes after the alarm, nobody near.
    backlight: u32,
    battery: Option<BatteryView>,
    battery_posts: usize,
    log: String,
}

/// Runs the radio for five minutes from `hour`, in a room at `lux`, on the settings `kept`.
fn run_radio(built: Built, hour: i8, lux: &str, kept: &str) -> Seen {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    write(&d.join("backlight/max_brightness"), "255\n");
    write(&d.join("backlight/brightness"), "255\n");
    write(&d.join("rtc/rtc0/since_epoch"), "1000\n");
    write(&d.join("rtc/rtc0/wakealarm"), "\n");
    write(&d.join("data").join(settings::FILE), kept);
    if built.light {
        write(&d.join("light/in_illuminance_input"), lux);
    }
    if built.battery {
        write(&d.join("hwmon/hwmon0/name"), "ina219\n");
        write(&d.join("hwmon/hwmon0/in1_input"), "11164\n");
        write(&d.join("hwmon/hwmon0/curr1_input"), "-178\n");
    }
    let text = DEVICES
        .replace("/sys/class/backlight", &d.display().to_string())
        .replace("/run/sensors", &d.display().to_string());
    let text = format!("{text}\n[paths]\ndata_dir = \"{}/data\"\n", d.display());
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .start_paused(true)
        .build()
        .unwrap();
    let (mut seen, log) = logged(|| rt.block_on(radio(config(&text), &roots(d), built, hour)));
    let level = fs::read_to_string(d.join("backlight/brightness")).unwrap();
    seen.backlight = level.trim().parse().unwrap();
    seen.log = log;
    seen
}

async fn radio(mut config: Config, roots: &Roots, built: Built, hour: i8) -> Seen {
    let mut hw = hardware::open(&config, roots);
    hw.leave_out_absent(&mut config);
    let user = settings::Store::open(&config);
    let mut tasks = JoinSet::new();

    let posts = Arc::new(Mutex::new(0));
    let posted = posts.clone();
    let battery = battery::start(&mut tasks, hw.gauge.take(), move |update| {
        assert!(matches!(update, UiUpdate::Battery(Some(_))), "{update:?}");
        *posted.lock().unwrap() += 1;
    });

    // The four controls are keys of one device: a button that is not fitted is a key that never
    // comes.
    hw.inputs.clear();
    let keys = [
        built.snooze.then_some(ButtonId::Snooze),
        Some(ButtonId::Standby),
    ];
    let pressed = keys
        .into_iter()
        .flatten()
        .map(|id| Ok(HalEvent::Button { id, pressed: true }));
    let (ringing, rings) = watch::channel(Some(Ringing {
        id: "a".into(),
        sound: RingSound::BuiltIn,
    }));
    let (_snoozed, snoozed) = watch::channel(None);
    let (_delay, idle_delay) = watch::channel(IdleDelay::Never);
    let (_preview, preview) = watch::channel(None);
    let (alarm, mut told) = mpsc::channel(4);
    let (lux, readings) = watch::channel(None);
    let parts = Parts {
        inputs: vec![Box::new(FakeInput::new(pressed))],
        backlight: hw.backlight.take(),
        lux: readings,
        ringing: rings,
        snoozed,
        alarm,
        activity: Arc::new(Activity::default()),
        idle_delay,
        night_rules: user.night_rules(),
        preview,
        battery: battery.clone(),
        streams: Box::new(|| false),
    };
    let from = date(2026, 12, 1)
        .at(hour, 0, 0, 0)
        .to_zoned(TimeZone::UTC)
        .unwrap();
    let start = tokio::time::Instant::now();
    let now = move || &from + jiff::SignedDuration::try_from(start.elapsed()).unwrap();
    let _standby = standby::spawn(&mut tasks, &config, parts, now, |_| {}, |_| {});

    let evening = async {
        tokio::time::sleep(Duration::from_secs(5)).await;
        ringing.send_replace(None);
        tokio::time::sleep(Duration::from_secs(300)).await;
    };
    tokio::select! {
        ended = serve(hw, lux, tasks) => panic!("{ended:?}"),
        () = evening => {}
    }
    let latest = *battery.borrow();
    let battery_posts = *posts.lock().unwrap();
    Seen {
        alarm: std::iter::from_fn(|| told.try_recv().ok()).collect(),
        mode: user.night_rules().borrow().mode,
        backlight: 0,
        battery: latest,
        battery_posts,
        log: String::new(),
    }
}

#[test]
fn a_radio_runs_with_what_it_was_built_with() {
    for n in 0..8 {
        let built = Built {
            battery: n & 1 != 0,
            light: n & 2 != 0,
            snooze: n & 4 != 0,
        };
        // The room says the opposite of the hour.
        for (hour, lux) in [(23, "300\n"), (12, "0\n")] {
            let seen = run_radio(built, hour, lux, "version = 1\n");
            let case = format!("{built:?} at {hour} h: {seen:?}");

            let alarm: &[_] = if built.snooze {
                &[AlarmInput::Snooze, AlarmInput::Stop]
            } else {
                &[AlarmInput::Stop]
            };
            assert_eq!(seen.alarm, alarm, "{case}");

            let (mode, night) = if built.light {
                (NightMode::Room, hour == 12)
            } else {
                (NightMode::Hours, hour == 23)
            };
            assert_eq!(seen.mode, mode, "{case}");
            let level = if night { DIM } else { BRIGHT };
            assert_eq!(seen.backlight, level, "{case}");

            let state = seen.battery.map(|b| (b.state, b.low));
            let known = built.battery.then_some((BatteryState::OnBattery, false));
            assert_eq!(state, known, "{case}");
            assert_eq!(seen.battery_posts, usize::from(built.battery), "{case}");

            let said = |what| seen.log.matches(what).count();
            let absent = usize::from(!built.battery);
            assert_eq!(said("battery: none found"), absent, "{case}");
            assert_eq!(said("does not answer"), 0, "{case}");
            let absent = usize::from(!built.light);
            assert_eq!(said("light_sensor: disabled"), absent, "{case}");
        }
    }
}

#[test]
fn a_radio_that_lost_its_sensor_follows_the_hours_whatever_was_kept() {
    let built = Built {
        battery: false,
        light: false,
        snooze: false,
    };
    for (hour, level) in [(23, DIM), (12, BRIGHT)] {
        let seen = run_radio(built, hour, "", "night_mode = \"room\"\nversion = 1\n");
        assert_eq!(seen.mode, NightMode::Hours, "{seen:?}");
        assert_eq!(seen.backlight, level, "{seen:?}");
    }
}
