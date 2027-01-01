use std::fs;
use std::path::Path;
use std::sync::{Arc, Mutex};

use futures_util::stream;
use melosik_config::Resample;
use melosik_core::{ButtonId, HalEvent};
use melosik_hal::EventStream;
use melosik_linux::keyboard::WindowInput;

use tokio::sync::watch;
use tokio::task::JoinSet;

use super::*;

mod absent_devices;
mod option_edges;

/// Waits for sources that must end on their own, so that one that never ends fails the test.
async fn bounded<F: Future>(run: F) -> F::Output {
    tokio::time::timeout(Duration::from_secs(30), run)
        .await
        .expect("still running after 30 s")
}

const DESKTOP: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../config/desktop.toml");

fn env() -> Env {
    Env {
        home: Some("/home/test".into()),
        ..Env::default()
    }
}

fn run(args: &[&str]) -> Start {
    start(args.iter().map(|a| a.to_string()), &env())
}

pub(crate) fn config(text: &str) -> Config {
    melosik_config::parse(text, None, &env()).unwrap()
}

fn unread() -> watch::Sender<Option<f32>> {
    watch::channel(None).0
}

fn roots(dir: &Path) -> Roots {
    Roots {
        hwmon: dir.join("hwmon"),
        rtc: dir.join("rtc"),
    }
}

thread_local! {
    static LOG: std::cell::RefCell<Vec<u8>> = const { std::cell::RefCell::new(Vec::new()) };
}

struct ThreadLog;

impl std::io::Write for ThreadLog {
    fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
        LOG.with_borrow_mut(|log| log.extend_from_slice(data));
        Ok(data.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Runs `f` with its thread's log captured as plain text.
pub(crate) fn logged<T>(f: impl FnOnce() -> T) -> (T, String) {
    // One global subscriber: a scoped one misses events when parallel tests hit the same
    // callsites first and cache them as uninteresting.
    static INIT: std::sync::Once = std::sync::Once::new();
    INIT.call_once(|| {
        let subscriber = tracing_subscriber::fmt()
            .with_ansi(false)
            .with_writer(|| ThreadLog)
            .finish();
        tracing::subscriber::set_global_default(subscriber).unwrap();
    });
    tracing::callsite::rebuild_interest_cache();
    LOG.with_borrow_mut(Vec::clear);
    let out = f();
    let text = LOG.with_borrow_mut(std::mem::take);
    (out, String::from_utf8(text).unwrap())
}

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

mod start_up {
    use super::*;

    #[test]
    fn informational_actions_print_without_loading_a_config() {
        let printed = |args: &[&str]| match run(args) {
            Start::Print(text) => text,
            other => panic!("{other:?}"),
        };
        assert_eq!(printed(&["--help", "--config", "/nonexistent"]), USAGE);
        assert_eq!(printed(&["--version"]), version());
        assert_eq!(printed(&["--print-default-config"]), DEFAULT_CONFIG);
        let outputs = printed(&["-l"]);
        assert!(
            outputs.contains("\nnull - ") || outputs.starts_with("null - "),
            "{outputs}"
        );
        assert!(outputs.contains("file:<path> - "), "{outputs}");
        assert!(printed(&["--check-config", "--config", DESKTOP]).contains("Melosik desktop"));
    }

    #[test]
    fn errors_exit_with_the_message_that_names_them() {
        let Start::Fail(text) = run(&["--bogus"]) else {
            panic!("expected a failure");
        };
        assert!(text.contains("--bogus") && text.ends_with(USAGE), "{text}");
        let Start::Fail(text) = run(&["--config", "/nonexistent/melosik.toml"]) else {
            panic!("expected a failure");
        };
        assert!(text.contains("/nonexistent/melosik.toml"), "{text}");
    }

    #[test]
    fn every_kept_squeezelite_option_reaches_the_config() {
        type Check = fn(&Config) -> bool;
        let cases: &[(&[&str], Check)] = &[
            (&["-n", "Kitchen"], |c| {
                c.player.name.as_deref() == Some("Kitchen")
            }),
            (&["-m", "ab:cd:ef:01:02:03"], |c| {
                c.player.mac.as_deref() == Some("ab:cd:ef:01:02:03")
            }),
            (&["-s", "lms:3500"], |c| {
                c.server.host.as_deref() == Some("lms") && c.server.slimproto_port == 3500
            }),
            (&["-o", "hw:1,0"], |c| c.audio.output == "hw:1,0"),
            (&["-a", "80:3"], |c| {
                (c.audio.alsa_buffer_ms, c.audio.alsa_periods) == (80, 3)
            }),
            (&["-b", "512:1024"], |c| {
                (c.audio.stream_buffer_kb, c.audio.output_buffer_kb) == (512, 1024)
            }),
            (&["-r", "48000,96000"], |c| {
                c.audio.rates == Some(vec![48000, 96000])
            }),
            (&["-p", "45"], |c| c.audio.realtime_priority == Some(45)),
            (&["-V", "Digital"], |c| {
                c.audio.mixer.as_deref() == Some("Digital")
            }),
            (&["-C", "30"], |c| c.audio.close_idle_s == Some(30)),
        ];
        for (args, check) in cases {
            let mut all = vec!["--config", DESKTOP];
            all.extend_from_slice(args);
            let Start::Run(launch) = run(&all) else {
                panic!("{args:?} does not run");
            };
            assert!(check(&launch.config), "{args:?} not in the config");
        }
        let Start::Run(launch) = run(&["--config", DESKTOP, "-u"]) else {
            panic!("-u does not run");
        };
        assert_eq!(launch.config.audio.resample, Resample::Auto);
        assert!(matches!(run(&["-l"]), Start::Print(_)));
    }

    #[test]
    fn every_refused_squeezelite_option_stops_with_its_name() {
        let refused = [
            "-c", "-e", "-d", "-f", "-N", "-M", "-z", "-P", "-D", "-v", "-L", "-U", "-X", "-t",
        ];
        for opt in refused {
            let Start::Fail(text) = run(&["--config", DESKTOP, opt]) else {
                panic!("{opt} is accepted");
            };
            assert!(text.contains(&format!("{opt}: unknown option")), "{text}");
        }
    }

    #[test]
    fn the_desktop_config_runs() {
        let Start::Run(launch) = run(&["--config", DESKTOP, "-n", "cli"]) else {
            panic!("expected a run");
        };
        assert_eq!(launch.config.player.name.as_deref(), Some("cli"));
        assert_eq!(launch.cli_name.as_deref(), Some("cli"));
        assert_eq!(launch.ready_file, None);
        assert!(launch.config.display.is_some());
        let Start::Run(launch) = run(&["--config", DESKTOP]) else {
            panic!("expected a run");
        };
        assert_eq!(launch.cli_name, None);
        let Start::Run(launch) = run(&["--config", DESKTOP, "--ready-file", "/r"]) else {
            panic!("expected a run");
        };
        assert_eq!(launch.ready_file, Some("/r".into()));
    }

    #[test]
    fn version_names_the_commit_when_known() {
        assert_eq!(format_version("1.2.3", Some("abc")), "melosik 1.2.3 (abc)");
        assert_eq!(format_version("1.2.3", Some("")), "melosik 1.2.3");
        assert_eq!(format_version("1.2.3", None), "melosik 1.2.3");
        assert!(version().starts_with(concat!("melosik ", env!("CARGO_PKG_VERSION"))));
    }
}

mod devices {
    use super::*;

    #[tokio::test]
    async fn no_absent_device_crashes_the_app() {
        let dir = tempfile::tempdir().unwrap();
        let tmp = dir.path().display();
        let text = format!(
            r#"version = 1
[backlight]
path = "{tmp}/sys/class/backlight/backlight"
[light_sensor]
path = "{tmp}/sys/bus/iio/devices/iio:device0"
[battery]
hwmon_name = "ina219"
empty_mv = 9000
full_mv = 12600
[rtc]
device = "{tmp}/dev/rtc0"
[inputs.snooze]
source = "gpio"
chip = "{tmp}/dev/gpiochip1"
line = 0
[inputs.standby]
source = "gpio"
chip = "{tmp}/dev/gpiochip1"
line_name = "STANDBY"
[inputs.knob]
source = "evdev"
device_name = "no such rotary"
axis = "REL_X"
[inputs.knob_button]
source = "evdev"
device = "{tmp}/dev/input/event9"
code = "KEY_ENTER"
"#
        );
        let (hw, log) = logged(|| hardware::open(&config(&text), &roots(dir.path())));
        for setting in [
            format!(r#"backlight.path = "{tmp}/sys/class/backlight/backlight""#),
            format!(r#"light_sensor.path = "{tmp}/sys/bus/iio/devices/iio:device0""#),
            format!(r#"rtc.device = "{tmp}/dev/rtc0""#),
            format!(r#"inputs.snooze.chip = "{tmp}/dev/gpiochip1", inputs.snooze.line = 0"#),
            r#"inputs.standby.line_name = "STANDBY""#.into(),
            r#"inputs.knob.device_name = "no such rotary", inputs.knob.axis = "REL_X""#.into(),
            format!(r#"inputs.knob_button.device = "{tmp}/dev/input/event9""#),
        ] {
            assert!(log.contains(&setting), "{setting} missing from:\n{log}");
        }
        assert_eq!(log.matches(" WARN ").count(), 7, "{log}");
        assert_eq!(log.matches("; retrying").count(), 4, "{log}");
        assert_eq!(hw.inputs.len(), 4, "a device missing at boot is retried");
        assert!(hw.keyboard.is_none());
        assert!(hw.backlight.is_none() && hw.light.is_none());
        assert!(hw.rtc.is_none());
        assert!(hw.gauge.is_some(), "a gauge is looked for at each reading");
        let functions: Vec<_> = hw
            .disabled
            .iter()
            .map(|line| line.split(':').next().unwrap())
            .collect();
        assert_eq!(functions, ["backlight", "light_sensor", "rtc"]);
        let served = tokio::time::timeout(
            Duration::from_millis(50),
            serve(hw, unread(), JoinSet::new()),
        );
        assert!(
            served.await.is_err(),
            "nothing to serve still runs until the app stops"
        );
    }

    #[tokio::test]
    async fn no_absent_device_crashes_the_app_when_inputs_are_left_out() {
        let text = r#"version = 1
[display]
backend = "winit"
[inputs.snooze]
source = "keyboard"
key = "S"
"#;
        let dir = tempfile::tempdir().unwrap();
        let (hw, log) = logged(|| hardware::open(&config(text), &roots(dir.path())));
        for function in ["inputs.standby", "inputs.knob_button", "inputs.knob"] {
            assert!(
                log.contains(&format!("{function}: disabled, not configured")),
                "{log}"
            );
        }
        assert_eq!(
            hw.disabled,
            [
                "inputs.standby: not configured",
                "inputs.knob_button: not configured",
                "inputs.knob: not configured",
                "backlight: not configured",
                "light_sensor: not configured",
                "battery: not configured",
                "rtc: not configured"
            ]
        );
        assert_eq!(hw.inputs.len(), 1, "the keyboard of the snooze key");
    }

    #[tokio::test]
    async fn a_missing_device_is_retried_but_a_wrong_key_is_disabled() {
        let dir = tempfile::tempdir().unwrap();
        let tmp = dir.path().display();
        let text = format!(
            r#"version = 1
[inputs.snooze]
source = "evdev"
device = "{tmp}/event0"
code = "KEY_S"
[inputs.knob]
source = "gpio"
chip = "{tmp}/gpiochip9"
line_a = 1
line_b = 2
[inputs.knob_button]
source = "evdev"
device = "{tmp}/event0"
code = "KEY_NOT_A_KEY"
"#
        );
        let hw = hardware::open(&config(&text), &roots(dir.path()));
        assert_eq!(hw.inputs.len(), 2, "the snooze key and the knob");
        assert_eq!(hw.disabled.len(), 6, "{:?}", hw.disabled);
        assert!(
            hw.disabled[1].contains("KEY_NOT_A_KEY"),
            "{:?}",
            hw.disabled
        );
    }

    #[tokio::test(start_paused = true)]
    async fn a_device_missing_at_boot_is_tried_again_without_ending() {
        use futures_util::StreamExt;
        let dir = tempfile::tempdir().unwrap();
        let tmp = dir.path().display();
        let text = format!(
            r#"version = 1
[inputs.snooze]
source = "evdev"
device = "{tmp}/event0"
code = "KEY_S"
[inputs.standby]
source = "gpio"
chip = "{tmp}/gpiochip9"
line = 3
[inputs.knob]
source = "evdev"
device = "{tmp}/event1"
axis = "REL_X"
"#
        );
        let hw = hardware::open(&config(&text), &roots(dir.path()));
        assert_eq!(hw.inputs.len(), 3);
        let mut streams: Vec<_> = hw.inputs.into_iter().map(|i| i.events()).collect();
        let start = tokio::time::Instant::now();
        for events in &mut streams {
            let next = tokio::time::timeout(Duration::from_secs(10), events.next());
            assert!(
                next.await.is_err(),
                "a missing device yields nothing and goes on"
            );
        }
        assert!(start.elapsed() >= Duration::from_secs(30));
    }

    #[tokio::test]
    async fn the_desktop_runs_without_hardware_on_the_keyboard() {
        let Start::Run(launch) = run(&["--config", DESKTOP]) else {
            panic!("expected a run");
        };
        let config = launch.config;
        let dir = tempfile::tempdir().unwrap();
        let (mut hw, log) = logged(|| hardware::open(&config, &roots(dir.path())));
        for function in ["backlight", "light_sensor", "battery", "rtc"] {
            assert!(
                log.contains(&format!("{function}: disabled, not configured")),
                "{log}"
            );
        }
        assert_eq!(
            hw.disabled,
            [
                "backlight: not configured",
                "light_sensor: not configured",
                "battery: not configured",
                "rtc: not configured"
            ]
        );
        let sink = hw.keyboard.take().unwrap();
        assert!(sink.post(WindowInput::Key {
            name: keys::from_text("s").unwrap(),
            pressed: true
        }));
        assert!(sink.post(WindowInput::Wheel {
            delta: keys::wheel_steps(-12.0)
        }));
        drop(sink);
        let events = Arc::new(Mutex::new(Vec::new()));
        let seen = events.clone();
        bounded(watch(std::mem::take(&mut hw.inputs), move |e| {
            seen.lock().unwrap().push(e)
        }))
        .await;
        assert_eq!(
            *events.lock().unwrap(),
            [
                HalEvent::Button {
                    id: ButtonId::Snooze,
                    pressed: true
                },
                HalEvent::Knob { delta: -1 }
            ]
        );
    }

    #[tokio::test]
    async fn unknown_keyboard_keys_are_disabled() {
        let text = r#"version = 1
[display]
[inputs.snooze]
source = "keyboard"
key = "Hyper"
[inputs.knob]
source = "keyboard"
keys = ["Up", "F13"]
"#;
        let dir = tempfile::tempdir().unwrap();
        let hw = hardware::open(&config(text), &roots(dir.path()));
        assert!(hw.keyboard.is_none() && hw.inputs.is_empty());
        assert!(hw.disabled[0].contains("\"Hyper\""), "{:?}", hw.disabled);
        assert!(
            hw.disabled[3].contains("inputs.knob.keys = [\"Up\", \"F13\"]"),
            "{:?}",
            hw.disabled
        );
    }

    #[tokio::test]
    async fn sysfs_devices_open_on_a_simulated_tree() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        write(&d.join("bl/max_brightness"), "255\n");
        write(&d.join("bl/brightness"), "0\n");
        write(&d.join("iio/in_illuminance_input"), "12.5\n");
        write(&d.join("hwmon/hwmon3/name"), "ina219\n");
        write(&d.join("hwmon/hwmon3/in1_input"), "11000\n");
        write(&d.join("hwmon/hwmon3/curr1_input"), "-200\n");
        write(&d.join("rtc/rtc0/since_epoch"), "1000\n");
        write(&d.join("rtc/rtc0/wakealarm"), "\n");
        let tmp = d.display();
        let text = format!(
            r#"version = 1
[backlight]
path = "{tmp}/bl"
[light_sensor]
path = "{tmp}/iio"
poll_ms = 100
[battery]
hwmon_name = "ina219"
current = "curr1_input"
current_sign = "discharge-positive"
empty_mv = 9000
full_mv = 12600
poll_s = 1
[rtc]
device = "/dev/rtc0"
"#
        );
        let (mut hw, log) = logged(|| hardware::open(&config(&text), &roots(d)));
        assert_eq!(hw.disabled.len(), 4, "{:?}", hw.disabled);
        assert_eq!(hw.backlight.as_ref().unwrap().max(), 255);
        assert!(log.contains("backlight: max_brightness 255"), "{log}");
        let (light, period) = hw.light.as_mut().unwrap();
        assert_eq!(
            (light.read_lux().unwrap(), *period),
            (12.5, Duration::from_millis(100))
        );
        let battery = hw.gauge.as_mut().unwrap();
        let reading = battery.gauge.read().unwrap();
        assert_eq!(reading.voltage_mv, 11000);
        // The board reports discharge as positive: -200 raw is 200 mA into the battery.
        assert_eq!(reading.current_ma, Some(200));
        assert_eq!(reading.source, melosik_core::PowerSource::Mains);
        assert_eq!(battery.period, Duration::from_secs(1));
        assert_eq!(battery.low_percent, 20);
        assert!(hw.rtc.is_some());
        let served = tokio::time::timeout(
            Duration::from_millis(50),
            serve(hw, unread(), JoinSet::new()),
        )
        .await;
        assert!(
            served.is_err(),
            "the sensors are polled until the app stops"
        );
    }
}

mod running {
    use super::*;

    fn gauge_with_sign(sign: &str) -> melosik_core::BatteryReading {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        write(&d.join("hwmon/hwmon3/name"), "ina219\n");
        write(&d.join("hwmon/hwmon3/in1_input"), "11000\n");
        write(&d.join("hwmon/hwmon3/curr1_input"), "-200\n");
        let text = format!(
            "version = 1\n[battery]\nhwmon_name = \"ina219\"\ncurrent = \"curr1_input\"\n\
             current_sign = \"{sign}\"\nempty_mv = 9000\nfull_mv = 12600\npoll_s = 1\n"
        );
        let (mut hw, _) = logged(|| hardware::open(&config(&text), &roots(d)));
        hw.gauge.as_mut().unwrap().gauge.read().unwrap()
    }

    #[test]
    fn the_current_sign_setting_decides_what_a_negative_current_means() {
        let charge = gauge_with_sign("charge-positive");
        assert_eq!(charge.current_ma, Some(-200));
        assert_eq!(charge.source, melosik_core::PowerSource::Battery);
        let discharge = gauge_with_sign("discharge-positive");
        assert_eq!(discharge.current_ma, Some(200));
        assert_eq!(discharge.source, melosik_core::PowerSource::Mains);
    }

    #[test]
    fn a_failing_sensor_is_logged_once_per_failure_streak() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .start_paused(true)
            .build()
            .unwrap();
        let (values, log) = logged(|| {
            rt.block_on(async {
                let values = Arc::new(Mutex::new(Vec::new()));
                let v = values.clone();
                let sensor = Blocking::new(Arc::new(Mutex::new(0)), Duration::from_secs(1), |r| {
                    let mut n = r.lock().unwrap();
                    *n += 1;
                    match *n {
                        2 | 3 | 5 => Err(io::Error::other("unreadable")),
                        n => Ok(n),
                    }
                });
                let polling =
                    tokio::spawn(poll("probe", Duration::from_secs(1), sensor, move |n| {
                        v.lock().unwrap().push(n)
                    }));
                tokio::time::sleep(Duration::from_millis(5500)).await;
                polling.abort();
                let _ = polling.await;
                Arc::try_unwrap(values).unwrap().into_inner().unwrap()
            })
        });
        assert_eq!(values, [1, 4, 6]);
        assert_eq!(log.matches("probe: unreadable").count(), 2, "{log}");
        assert_eq!(log.matches("probe: readable again").count(), 2, "{log}");
    }

    struct Lost;

    impl InputSource for Lost {
        fn events(self: Box<Self>) -> EventStream {
            Box::pin(stream::iter([Err(io::Error::other("gone"))]))
        }
    }

    #[tokio::test]
    async fn a_lost_source_does_not_stop_the_others() {
        let (sink, input) = melosik_linux::keyboard::keyboard(
            {
                let mut map = melosik_linux::keyboard::KeyMap::default();
                map.bind_button("P", ButtonId::Standby);
                map
            },
            4,
        );
        sink.post(WindowInput::Key {
            name: "p".into(),
            pressed: true,
        });
        drop(sink);
        let mut events = Vec::new();
        bounded(watch(vec![Box::new(Lost), Box::new(input)], |e| {
            events.push(e)
        }))
        .await;
        assert_eq!(
            events,
            [HalEvent::Button {
                id: ButtonId::Standby,
                pressed: true
            }]
        );
    }

    #[tokio::test(start_paused = true)]
    async fn a_failing_sensor_is_polled_again_without_stopping() {
        let reads = Arc::new(Mutex::new(0));
        let values = Arc::new(Mutex::new(Vec::new()));
        let v = values.clone();
        let sensor = Blocking::new(reads, Duration::from_secs(1), |r| {
            let mut n = r.lock().unwrap();
            *n += 1;
            match *n {
                2 | 3 => Err(io::Error::other("unreadable")),
                n => Ok(n),
            }
        });
        let polling = tokio::spawn(poll("test", Duration::from_secs(1), sensor, move |n| {
            v.lock().unwrap().push(n)
        }));
        tokio::time::sleep(Duration::from_millis(4500)).await;
        polling.abort();
        assert_eq!(*values.lock().unwrap(), [1, 4, 5]);
    }

    /// Blocks on its first read until released, then answers at once.
    struct Stuck {
        release: std::sync::mpsc::Receiver<()>,
        reads: Arc<Mutex<u32>>,
    }

    fn stuck_read(s: &mut Stuck) -> io::Result<u32> {
        let n = {
            let mut reads = s.reads.lock().unwrap();
            *reads += 1;
            *reads
        };
        if n == 1 {
            // Bounded so that a regression fails the test instead of hanging it.
            let _ = s.release.recv_timeout(Duration::from_secs(60));
        }
        Ok(n)
    }

    #[test]
    fn a_hung_sensor_does_not_delay_another_source() {
        // The pool of the real io runtime: one thread held by the hung read leaves one.
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .max_blocking_threads(2)
            .build()
            .unwrap()
            .block_on(hung_sensor_on_the_io_runtime());
    }

    async fn hung_sensor_on_the_io_runtime() {
        let (release, wait) = std::sync::mpsc::channel();
        let reads = Arc::new(Mutex::new(0));
        let stuck = Stuck {
            release: wait,
            reads: reads.clone(),
        };
        let stuck_values = Arc::new(Mutex::new(Vec::new()));
        let v = stuck_values.clone();
        let hung = tokio::spawn(poll(
            "stuck",
            Duration::from_millis(10),
            Blocking::new(stuck, Duration::from_millis(30), stuck_read),
            move |n| v.lock().unwrap().push(n),
        ));
        let quick = Arc::new(Mutex::new(0));
        let q = quick.clone();
        let other = tokio::spawn(poll(
            "quick",
            Duration::from_millis(10),
            Blocking::new((), Duration::from_millis(30), |()| Ok(())),
            move |()| *q.lock().unwrap() += 1,
        ));
        // Under the 60 s the hung read gives up by itself, so a stacked read still shows.
        let deadline = tokio::time::Instant::now() + Duration::from_secs(30);
        while *quick.lock().unwrap() < 10 && tokio::time::Instant::now() < deadline {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        let quick_reads = *quick.lock().unwrap();
        assert!(
            quick_reads >= 10,
            "only {quick_reads} reads of the other source"
        );
        assert_eq!(
            *reads.lock().unwrap(),
            1,
            "a read was stacked on the hung one"
        );
        release.send(()).unwrap();
        let deadline = tokio::time::Instant::now() + Duration::from_secs(30);
        while stuck_values.lock().unwrap().is_empty() && tokio::time::Instant::now() < deadline {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        hung.abort();
        other.abort();
        let values = stuck_values.lock().unwrap();
        assert_eq!(values.first(), Some(&2), "the device came back: {values:?}");
    }

    #[tokio::test]
    async fn a_value_that_comes_too_late_is_dropped_off_the_io_thread() {
        struct Dropped(std::sync::mpsc::Sender<std::thread::ThreadId>);
        impl Drop for Dropped {
            fn drop(&mut self) {
                let _ = self.0.send(std::thread::current().id());
            }
        }
        let (dropped, on) = std::sync::mpsc::channel();
        let (release, wait) = std::sync::mpsc::channel::<()>();
        let mut device = Blocking::new((), Duration::from_millis(500), |()| {
            Err(io::Error::other("nothing"))
        });
        let late = device.run(move |()| {
            let _ = wait.recv_timeout(Duration::from_secs(60));
            Ok(Dropped(dropped))
        });
        assert!(late.await.is_err());
        release.send(()).unwrap();
        bounded(async {
            while device.read().await.err().unwrap().to_string() != "nothing" {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await;
        assert_ne!(on.try_recv().unwrap(), std::thread::current().id());
    }

    #[tokio::test]
    async fn a_driver_that_panics_loses_its_device() {
        let mut sensor = Blocking::new((), Duration::from_secs(1), |()| -> io::Result<()> {
            panic!("driver bug")
        });
        let first = sensor.read().await.unwrap_err().to_string();
        assert!(first.contains("panic"), "{first}");
        let then = sensor.read().await.unwrap_err().to_string();
        assert!(then.contains("lost"), "{then}");
    }

    #[test]
    fn a_panicking_io_task_ends_serve_with_an_error() {
        let rt = io_runtime(2).unwrap();
        let mut tasks = JoinSet::new();
        {
            let _io = rt.enter();
            tasks.spawn(std::future::pending::<()>());
            tasks.spawn(async {});
            tasks.spawn(async { panic!("io bug") });
        }
        let (panicked, log) = logged(|| {
            rt.block_on(async {
                tokio::time::timeout(
                    Duration::from_secs(10),
                    serve(Hardware::default(), unread(), tasks),
                )
                .await
                .unwrap_or_else(|_| panic!("a panicked task did not end serve"))
            })
        });
        assert!(panicked.0.contains("panicked"), "{panicked:?}");
        assert!(
            log.contains("ERROR") && log.contains("exiting with 70"),
            "{log}"
        );
    }

    const SENSORS: &str = "version = 1\n[light_sensor]\npath = \"/none/iio\"\n\
        [battery]\nhwmon_name = \"ina219\"\nempty_mv = 9000\nfull_mv = 12600\n";

    #[test]
    fn the_blocking_pool_has_a_thread_per_device_plus_lookups_and_writes() {
        assert_eq!(blocking_threads(&config("version = 1\n")), 5);
        assert_eq!(blocking_threads(&config(SENSORS)), 7);
        let backlight = "version = 1\n[backlight]\npath = \"/none/bl\"\n";
        assert_eq!(blocking_threads(&config(backlight)), 7);
        let port = "version = 1\n[audio]\nstatus_port = \"/none/tty\"\n";
        assert_eq!(blocking_threads(&config(port)), 6);
    }

    /// Two sensor reads hung in their driver and two hung name lookups: does a file write still
    /// get a blocking thread within `wait`?
    fn write_through_hung_drivers(pool: usize, wait: Duration) -> bool {
        let rt = io_runtime(pool).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let (release, hung) = std::sync::mpsc::channel::<()>();
        let hang = |rx: &mut std::sync::mpsc::Receiver<()>| rx.recv().map_err(io::Error::other);
        let (light_tx, light_rx) = std::sync::mpsc::channel();
        let (gauge_tx, gauge_rx) = std::sync::mpsc::channel();
        let (tried, tried_rx) = std::sync::mpsc::channel::<()>();
        let wrote = rt.block_on(async {
            let mut light = Blocking::new(light_rx, Duration::from_millis(20), hang);
            let mut gauge = Blocking::new(gauge_rx, Duration::from_millis(20), hang);
            let lookup = tokio::task::spawn_blocking(move || hung.recv());
            let trial = tokio::task::spawn_blocking(move || tried_rx.recv());
            for _ in 0..3 {
                assert!(light.read().await.is_err());
                assert!(gauge.read().await.is_err());
            }
            let path = dir.path().to_owned();
            let stored = identity::Stored {
                name: Some("Kitchen".into()),
                ..identity::Stored::default()
            };
            let write = tokio::task::spawn_blocking(move || identity::save(&path, &stored));
            let wrote = matches!(tokio::time::timeout(wait, write).await, Ok(Ok(Ok(()))));
            for tx in [light_tx, gauge_tx, release, tried] {
                tx.send(()).unwrap();
            }
            let _ = lookup.await;
            let _ = trial.await;
            wrote
        });
        wrote && dir.path().join(identity::FILE).exists()
    }

    #[test]
    fn a_hung_sensor_driver_does_not_hold_the_file_writes() {
        let pool = blocking_threads(&config(SENSORS));
        assert!(write_through_hung_drivers(pool, Duration::from_secs(10)));
        // Without the threads kept for writes, the same write waits behind the hung reads.
        assert!(!write_through_hung_drivers(
            pool - 3,
            Duration::from_millis(100)
        ));
    }
}
