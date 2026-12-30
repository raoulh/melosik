use std::fs;

use super::*;

const DESKTOP: &str = include_str!("../../../config/desktop.toml");
// The shape of a board config; the real one in src/system is checked by bin/test.
const BOARD: &str = r#"version = 1
[audio]
realtime_priority = 45
[eq]
preamp_db = -6.0
filters = [{ type = "highpass", freq_hz = 70.0, q = 0.707, gain_db = 0.0 }]
limiter.threshold_db = -1.0
[display]
backend = "linuxkms"
[battery]
hwmon_name = "ina219"
empty_mv = 9000
full_mv = 12600
[rtc]
device = "/dev/rtc0"
[inputs.snooze]
source = "gpio"
chip = "gpiochip1"
line = 0
active_low = true
[inputs.knob]
source = "evdev"
device_name = "rotary@0"
axis = "REL_X"
[paths]
data_dir = "/data/melosik"
[system]
healthy_command = ["rauc", "status", "mark-good"]
clock_command = ["clock", "--board"]
"#;

fn env() -> Env {
    Env {
        home: Some("/home/me".into()),
        system_config: "/nonexistent/melosik.toml".into(),
        ..Env::default()
    }
}

fn ok(text: &str) -> Config {
    parse(text, Some("/f.toml".into()), &env()).unwrap()
}

fn fail(text: &str) -> ConfigError {
    parse(text, Some("/f.toml".into()), &env()).unwrap_err()
}

fn fail_msg(text: &str) -> String {
    fail(text).to_string()
}

#[test]
fn the_desktop_example_is_valid() {
    let c = ok(DESKTOP);
    assert_eq!(c.player.name.as_deref(), Some("Melosik desktop"));
    assert_eq!(c.server.host.as_deref(), Some("127.0.0.1"));
    let d = c.display.unwrap();
    assert_eq!(
        (d.backend, d.size, d.diagonal_mm),
        (Backend::Winit, Some((720, 720)), Some(101.6))
    );
    assert_eq!(
        c.inputs.knob,
        Some(KnobInput::Keyboard {
            up: "Up".into(),
            down: "Down".into()
        })
    );
    assert_eq!(c.log.level, Level::Debug);
    assert_eq!(c.backlight, None);
}

#[test]
fn a_board_config_is_valid() {
    let c = ok(BOARD);
    assert_eq!(c.audio.realtime_priority, Some(45));
    let eq = c.eq.unwrap();
    assert_eq!(eq.filters[0].kind, FilterKind::Highpass);
    assert_eq!(eq.limiter.unwrap().threshold_db, -1.0);
    assert_eq!(c.display.unwrap().backend, Backend::Linuxkms);
    assert_eq!(
        c.battery.as_ref().unwrap().scale,
        BatteryScale::Line {
            empty_mv: 9000,
            full_mv: 12600
        }
    );
    assert_eq!(c.rtc.unwrap().device, PathBuf::from("/dev/rtc0"));
    assert_eq!(
        c.inputs.snooze,
        Some(ButtonInput::Gpio {
            chip: Some("gpiochip1".into()),
            line: LineRef::Offset(0),
            active_low: true,
            debounce_ms: 20
        })
    );
    assert_eq!(
        c.inputs.knob,
        Some(KnobInput::Evdev {
            device: DeviceRef::Name("rotary@0".into()),
            axis: "REL_X".into(),
            steps_per_notch: 1,
            reversed: false,
        })
    );
    assert_eq!(c.paths.data_dir, PathBuf::from("/data/melosik"));
    assert_eq!(c.system.healthy_command.unwrap()[0], "rauc");
    assert_eq!(c.system.clock_command.unwrap(), ["clock", "--board"]);
}

#[test]
fn defaults_are_a_desktop_without_hardware() {
    let c = load_with(&Cli::default(), &env()).unwrap();
    assert_eq!(c.file, None);
    assert_eq!(c.display.as_ref().unwrap().size, Some((720, 720)));
    assert_eq!(
        c.inputs.snooze,
        Some(ButtonInput::Keyboard { key: "S".into() })
    );
    assert_eq!(c.audio, Audio::default());
    assert_eq!(c.audio.output, "default");
    assert_eq!(
        (c.server.slimproto_port, c.server.http_port, c.server.host),
        (3483, 9000, None)
    );
    assert_eq!(
        (c.alarm.volume, c.alarm.snooze_min, c.alarm.ring_max_min),
        (50, 9, 60)
    );
    assert_eq!(
        c.paths.data_dir,
        PathBuf::from("/home/me/.local/share/melosik")
    );
    assert_eq!(c.paths.cache_dir, PathBuf::from("/home/me/.cache/melosik"));
    assert_eq!(c.paths.cover_cache_mb, 32);
    assert_eq!(c.paths.data_unavailable, None);
    assert_eq!(c.paths.data_repaired, None);
    assert!(c.ui.waveform);
    assert_eq!(c.log, Log::default());
    assert_eq!(c.system.watchdog_s, 10);
    assert_eq!(c.system.version_file, None);
    assert!(c.eq.is_none() && c.backlight.is_none() && c.light_sensor.is_none());
    assert!(c.battery.is_none() && c.rtc.is_none());
}

#[test]
fn the_waveform_setting_is_on_by_default_and_takes_only_a_boolean() {
    let parsed = |ui: &str| parse(&format!("version = 1\n[ui]\n{ui}"), None, &env());
    assert!(parsed("").unwrap().ui.waveform);
    let e = parsed("waveform = \"no\"").unwrap_err();
    assert_eq!(e.key, "ui.waveform");
    assert_eq!(parsed("wave = true").unwrap_err().key, "ui.wave");
}

#[test]
fn the_waveform_and_the_marker_of_a_lost_partition_are_read() {
    let c = ok(
        "version = 1\n[ui]\nwaveform = false\n[paths]\ndata_unavailable = \"/run/lost\"\n\
         data_repaired = \"/run/repaired\"",
    );
    assert!(!c.ui.waveform);
    assert_eq!(c.paths.data_unavailable, Some("/run/lost".into()));
    assert_eq!(c.paths.data_repaired, Some("/run/repaired".into()));
    let c = ok("version = 1\n[ui]");
    assert!(c.ui.waveform);
}

#[test]
fn the_delay_the_output_does_not_report_is_none_unless_given() {
    for (text, want) in [
        ("", 0),
        ("output_delay_ms = 0", 0),
        ("output_delay_ms = 8", 8),
        ("output_delay_ms = 500", 500),
    ] {
        let c = ok(&format!("version = 1\n[audio]\n{text}"));
        assert_eq!(c.audio.output_delay_ms, want, "{text}");
    }
}

#[test]
fn the_status_port_of_the_amplifier_is_none_unless_given() {
    assert_eq!(ok("version = 1\n[audio]").audio.status_port, None);
    let c = ok("version = 1\n[audio]\nstatus_port = \"/dev/amp\"");
    assert_eq!(c.audio.status_port, Some("/dev/amp".into()));
}

#[test]
fn an_absent_section_disables_its_feature() {
    let c = ok("version = 1");
    assert!(c.display.is_none() && c.eq.is_none() && c.backlight.is_none());
    assert!(c.light_sensor.is_none() && c.battery.is_none() && c.rtc.is_none());
    assert_eq!(c.inputs, Inputs::default());
}

#[test]
fn hardware_sections_take_their_defaults() {
    let c = ok(r#"version = 1
[backlight]
path = "/sys/bl"
[light_sensor]
path = "/sys/iio"
[battery]
hwmon_name = "ina219"
empty_mv = 9000
full_mv = 12600
[rtc]
device = "/dev/rtc"
[eq]
filters = [{ type = "peaking", freq_hz = 1000.0 }]
limiter.threshold_db = -3.0
"#);
    assert_eq!(c.backlight.unwrap().min_percent, 5);
    let l = c.light_sensor.unwrap();
    assert_eq!((l.channel.as_str(), l.poll_ms), ("in_illuminance", 1000));
    let b = c.battery.unwrap();
    assert_eq!(
        (b.voltage.as_str(), b.current, b.current_sign, b.poll_s),
        ("in1_input", None, CurrentSign::ChargePositive, 10)
    );
    assert_eq!((b.low_percent, b.low_light_percent), (20, 50));
    assert!(b.in_settings);
    assert!(c.rtc.unwrap().wake);
    let eq = c.eq.unwrap();
    assert_eq!((eq.preamp_db, eq.filters[0].gain_db), (0.0, 0.0));
    assert_eq!(eq.filters[0].q, std::f64::consts::FRAC_1_SQRT_2);
    assert_eq!(
        eq.limiter,
        Some(Limiter {
            threshold_db: -3.0,
            release_ms: 100
        })
    );
    let c = ok("version = 1\n[eq]\nlimiter.threshold_db = -2.0\n");
    assert_eq!(c.eq.unwrap().limiter.unwrap().release_ms, 100);
}

#[test]
fn each_part_of_the_network_is_optional() {
    assert_eq!(ok("version = 1\n").network, Network::default());
    let c = ok("version = 1\n[network]\nwired = \"fifteen-letters\"\n");
    assert_eq!(c.network.wired.as_deref(), Some("fifteen-letters"));
    assert_eq!(c.network.wpa_socket, None);
    let c = ok("version = 1\n[network]\nwpa_socket = \"/run/wpa/wlan0\"\n");
    assert_eq!(c.network.wpa_socket, Some("/run/wpa/wlan0".into()));
    assert_eq!(c.network.wired, None);
}

#[test]
fn an_unknown_key_is_named_with_its_position() {
    let e = fail("version = 1\n\n[displya]\nsize = \"1x1\"\n");
    assert_eq!(e.key, "displya");
    assert_eq!(e.problem, "unknown key");
    assert_eq!(e.position.map(|p| p.0), Some(3));
    let e = fail("version = 1\n[display]\nsise = \"1x1\"\n");
    assert_eq!(e.key, "display.sise");
    assert!(
        e.to_string()
            .starts_with("melosik: config error: /f.toml:3:"),
        "{e}"
    );
}

#[test]
fn an_unknown_value_lists_the_accepted_ones() {
    let e = fail("version = 1\n[inputs.knob]\nsource = \"gpi\"\n");
    assert_eq!(e.key, "inputs.knob.source");
    assert_eq!(
        e.problem,
        "unknown value \"gpi\", expected one of \"evdev\", \"gpio\", \"keyboard\""
    );
    assert_eq!(e.position, Some((3, 10)));
}

#[test]
fn a_wrong_type_names_the_key() {
    let e = fail("version = 1\n[server]\nslimproto_port = \"x\"\n");
    assert_eq!(e.key, "server.slimproto_port");
    assert_eq!(e.position, Some((3, 18)));
    let e = fail("version = 1\n[eq]\nfilters = [{ type = \"lowpass\", freq_hz = \"hi\" }]\n");
    assert_eq!(e.key, "eq.filters[0].freq_hz");
    let e = fail("version = 1\n[audio]\noutput_delay_ms = -1\n");
    assert_eq!(e.key, "audio.output_delay_ms");
}

#[test]
fn a_missing_required_key_is_named() {
    let e = fail("version = 1\n[backlight]\nmin_percent = 3\n");
    assert_eq!(
        (e.key.as_str(), e.problem.as_str()),
        ("backlight.path", "required")
    );
}

#[test]
fn a_syntax_error_gives_its_position() {
    let e = fail("version = 1\n[audio\n");
    assert_eq!(e.key, "");
    assert_eq!(e.position.map(|p| p.0), Some(2));
}

#[test]
fn the_version_is_required_and_checked() {
    assert_eq!(
        fail_msg("[log]\nlevel = \"info\""),
        "melosik: config error: /f.toml: version: required, expected 1"
    );
    assert_eq!(
        fail("version = 2").problem,
        "unsupported version 2, expected 1"
    );
}

#[test]
fn values_out_of_range_are_refused() {
    let cases = [
        ("[player]\nmac = \"nope\"", "player.mac"),
        ("[audio]\nrealtime_priority = 0", "audio.realtime_priority"),
        ("[audio]\nstream_buffer_kb = 63", "audio.stream_buffer_kb"),
        ("[audio]\nfile_stamps = \"rel.rec\"", "audio.file_stamps"),
        ("[audio]\noutput_delay_ms = 501", "audio.output_delay_ms"),
        ("[audio]\nstatus_port = \"ttyACM0\"", "audio.status_port"),
        ("[alarm]\nvolume = 101", "alarm.volume"),
        ("[alarm]\nsound = \"rel.wav\"", "alarm.sound"),
        ("[alarm]\nsnooze_min = 0", "alarm.snooze_min"),
        ("[alarm]\nring_max_min = 0", "alarm.ring_max_min"),
        ("[night]\ndark_lux = -1.0", "night.dark_lux"),
        ("[night]\ndark_lux = nan", "night.dark_lux"),
        ("[night]\nlight_lux = inf", "night.light_lux"),
        ("[night]\ndark_lux = 6.0", "night.light_lux"),
        ("[night]\nbright_lux = nan", "night.bright_lux"),
        ("[night]\nbright_lux = 6.0", "night.bright_lux"),
        ("[night]\nhold_s = 0", "night.hold_s"),
        ("[night]\nhold_s = 3601", "night.hold_s"),
        ("[night]\nidle_s = 4", "night.idle_s"),
        ("[night]\nmax_percent = 0", "night.max_percent"),
        ("[night]\nmax_percent = 101", "night.max_percent"),
        (
            "[night]\nmax_percent = 4\n[backlight]\npath = \"/b\"",
            "night.max_percent",
        ),
        ("[backlight]\npath = \"rel\"", "backlight.path"),
        (
            "[backlight]\npath = \"/b\"\nmin_percent = 101",
            "backlight.min_percent",
        ),
        ("[light_sensor]\npath = \"rel\"", "light_sensor.path"),
        (
            "[light_sensor]\npath = \"/l\"\npoll_ms = 99",
            "light_sensor.poll_ms",
        ),
        (
            "[eq]\nfilters = [{ type = \"peaking\", freq_hz = 0.0 }]",
            "eq.filters[0].freq_hz",
        ),
        (
            "[eq]\nfilters = [{ type = \"lowpass\", freq_hz = 1.0 }, { type = \"peaking\", freq_hz = 1.0, q = -1.0 }]",
            "eq.filters[1].q",
        ),
        (
            "[battery]\nhwmon_name = \"\"\nempty_mv = 9\nfull_mv = 10",
            "battery.hwmon_name",
        ),
        (
            "[battery]\nhwmon_name = \"x\"\nempty_mv = 9\nfull_mv = 9",
            "battery.full_mv",
        ),
        (
            "[battery]\nhwmon_name = \"x\"\nempty_mv = 9\nfull_mv = 10\npoll_s = 0",
            "battery.poll_s",
        ),
        (
            "[battery]\nhwmon_name = \"x\"\nempty_mv = 9\nfull_mv = 10\nlow_percent = 0",
            "battery.low_percent",
        ),
        (
            "[battery]\nhwmon_name = \"x\"\nempty_mv = 9\nfull_mv = 10\nlow_percent = 51",
            "battery.low_percent",
        ),
        (
            "[battery]\nhwmon_name = \"x\"\nempty_mv = 9\nfull_mv = 10\nlow_light_percent = 4",
            "battery.low_light_percent",
        ),
        (
            "[battery]\nhwmon_name = \"x\"\nempty_mv = 9\nfull_mv = 10\nlow_light_percent = 101",
            "battery.low_light_percent",
        ),
        ("[rtc]\ndevice = \"rtc0\"", "rtc.device"),
        ("[network]\nwpa_socket = \"wlan0\"", "network.wpa_socket"),
        ("[network]\nwired = \"\"", "network.wired"),
        ("[network]\nwired = \"..\"", "network.wired"),
        ("[network]\nwired = \"../rtc\"", "network.wired"),
        ("[network]\nwired = \"eth 0\"", "network.wired"),
        ("[network]\nwired = \"sixteen-letters-\"", "network.wired"),
        ("[log]\nmetrics_interval_s = 0", "log.metrics_interval_s"),
        ("[system]\nwatchdog_s = 2", "system.watchdog_s"),
        (
            "[system]\nversion_file = \"etc/version\"",
            "system.version_file",
        ),
        ("[display]\nrotation = 45", "display.rotation"),
        ("[display]\nsize = \"720\"", "display.size"),
        ("[display]\nsize = \"0x720\"", "display.size"),
        ("[display]\nsize = \"720x0\"", "display.size"),
        ("[display]\nscale = 0.1", "display.scale"),
        ("[paths]\ndata_dir = \"data\"", "paths.data_dir"),
        ("[paths]\ncache_dir = \"cache\"", "paths.cache_dir"),
        (
            "[paths]\ndata_unavailable = \"run/lost\"",
            "paths.data_unavailable",
        ),
        (
            "[paths]\ndata_repaired = \"run/repaired\"",
            "paths.data_repaired",
        ),
    ];
    for (text, key) in cases {
        let e = fail(&format!("version = 1\n{text}\n"));
        assert_eq!(e.key, key, "{text}");
        assert_eq!(e.position, None, "{text}");
        assert_eq!(e.file, Some("/f.toml".into()));
    }
    let c =
        ok("version = 1\n[player]\nmac = \"AB:CD:EF:12:34:56\"\n[audio]\nrealtime_priority = 99\n");
    assert_eq!(c.player.mac.as_deref(), Some("AB:CD:EF:12:34:56"));
    let floors = "version = 1\n[light_sensor]\npath = \"/l\"\npoll_ms = 100\n\
                  [battery]\nhwmon_name = \"x\"\nempty_mv = 9\nfull_mv = 10\npoll_s = 1\n\
                  [audio]\nstream_buffer_kb = 64\n";
    let c = ok(floors);
    assert_eq!(c.audio.stream_buffer_kb, 64);
    assert_eq!(c.light_sensor.unwrap().poll_ms, 100);
    for low in [1, 50] {
        let c = ok(&format!(
            "version = 1\n[battery]\nhwmon_name = \"x\"\nempty_mv = 9\nfull_mv = 10\n\
             low_percent = {low}\n"
        ));
        assert_eq!(c.battery.unwrap().low_percent, low);
    }
    for light in [5, 100] {
        let c = ok(&format!(
            "version = 1\n[battery]\nhwmon_name = \"x\"\nempty_mv = 9\nfull_mv = 10\n\
             low_light_percent = {light}\nin_settings = false\n"
        ));
        let b = c.battery.unwrap();
        assert_eq!((b.low_light_percent, b.in_settings), (light, false));
    }
}

fn battery_with(scale: &str) -> String {
    format!("version = 1\n[battery]\nhwmon_name = \"x\"\n{scale}\n")
}

#[test]
fn a_battery_takes_a_discharge_curve() {
    let c = ok(&battery_with(
        "curve_mv = [0, 1, 20, 30, 40, 50, 60, 70, 80, 90, 91]",
    ));
    assert_eq!(
        c.battery.unwrap().scale,
        BatteryScale::Curve([0, 1, 20, 30, 40, 50, 60, 70, 80, 90, 91])
    );
}

#[test]
fn a_battery_takes_one_whole_scale_and_only_one() {
    const CURVE: &str = "curve_mv = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11]";
    let cases = [
        ("curve_mv = []".into(), "curve_mv", "0 voltages"),
        (
            "curve_mv = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10]".into(),
            "curve_mv",
            "10 voltages",
        ),
        (
            "curve_mv = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12]".into(),
            "curve_mv",
            "12 voltages",
        ),
        (
            "curve_mv = [1, 1, 3, 4, 5, 6, 7, 8, 9, 10, 11]".into(),
            "curve_mv",
            "1 must be above 1",
        ),
        (
            "curve_mv = [1, 2, 3, 4, 5, 6, 7, 8, 9, 11, 10]".into(),
            "curve_mv",
            "10 must be above 11",
        ),
        (
            format!("{CURVE}\nempty_mv = 1"),
            "empty_mv",
            "with curve_mv",
        ),
        (format!("{CURVE}\nfull_mv = 11"), "full_mv", "with curve_mv"),
        (
            format!("{CURVE}\nempty_mv = 1\nfull_mv = 11"),
            "empty_mv",
            "with curve_mv",
        ),
        ("empty_mv = 9".into(), "full_mv", "with empty_mv"),
        ("full_mv = 9".into(), "empty_mv", "with full_mv"),
        (String::new(), "curve_mv", "or empty_mv and full_mv"),
    ];
    for (scale, key, problem) in cases {
        let e = fail(&battery_with(&scale));
        assert_eq!(e.key, format!("battery.{key}"), "{scale}");
        assert!(e.to_string().contains(problem), "{scale}: {e}");
    }
}

#[test]
fn a_platform_hides_a_light_setting_with_its_own_key() {
    let read = |line: &str| {
        let c = ok(&format!(
            "version = 1\n[backlight]\npath = \"/b\"\n{line}[light_sensor]\npath = \"/l\"\n{line}"
        ));
        (
            c.backlight.unwrap().in_settings,
            c.light_sensor.unwrap().in_settings,
        )
    };
    assert_eq!(read(""), (true, true));
    assert_eq!(read("in_settings = false\n"), (false, false));
}

#[test]
fn the_night_has_defaults_and_takes_its_keys() {
    let n = ok("version = 1\n").night;
    assert_eq!((n.dark_lux, n.light_lux, n.bright_lux), (2.0, 6.0, 200.0));
    assert_eq!((n.hold_s, n.idle_s, n.max_percent), (30, 60, 20));
    assert_eq!((n.from.minutes, n.to.minutes), (22 * 60, 7 * 60));
    let n = ok(
        "version = 1\n[night]\ndark_lux = 0\nlight_lux = 1\nbright_lux = 2\nhold_s = 1\nidle_s = 5\n\
         from = \"23:59\"\nto = \"00:00\"\nmax_percent = 5\n[backlight]\npath = \"/b\"\n",
    )
    .night;
    assert_eq!((n.dark_lux, n.light_lux, n.bright_lux), (0.0, 1.0, 2.0));
    assert_eq!((n.hold_s, n.idle_s, n.max_percent), (1, 5, 5));
    assert_eq!((n.from.minutes, n.to.minutes), (1439, 0));
}

#[test]
fn a_time_that_is_not_one_names_its_key() {
    for bad in [
        "24:00", "7:00", "07:60", "07", "+7:00", "07:0", "", "07:00:00",
    ] {
        let e = fail(&format!("version = 1\n[night]\nfrom = \"{bad}\"\n"));
        assert_eq!(e.key, "night.from", "{bad}");
        assert!(e.problem.contains("expected \"HH:MM\""), "{}", e.problem);
    }
}

#[test]
fn an_equalizer_out_of_its_ranges_is_refused_and_the_bounds_are_taken() {
    let second = |keys: &str| {
        format!(
            "filters = [{{ type = \"lowpass\", freq_hz = 50 }}, {{ type = \"peaking\", {keys} }}]"
        )
    };
    let cases = [
        ("freq_hz = V", "eq.filters[1].freq_hz", 1.0, 384_000.0),
        ("freq_hz = 50, q = V", "eq.filters[1].q", 0.1, 100.0),
        (
            "freq_hz = 50, gain_db = V",
            "eq.filters[1].gain_db",
            -24.0,
            24.0,
        ),
        ("preamp_db = V", "eq.preamp_db", -24.0, 24.0),
        (
            "limiter.threshold_db = V",
            "eq.limiter.threshold_db",
            -60.0,
            0.0,
        ),
    ];
    for (keys, key, min, max) in cases {
        let with = |v: &str| {
            let keys = keys.replace('V', v);
            let keys = if key.starts_with("eq.filters") {
                second(&keys)
            } else {
                keys
            };
            format!("version = 1\n[eq]\n{keys}\n")
        };
        for v in [min, max] {
            ok(&with(&format!("{v:?}")));
        }
        for v in [
            min - 0.01,
            max + 0.01,
            f64::NAN,
            f64::INFINITY,
            -f64::INFINITY,
        ] {
            let v = match v {
                v if v.is_nan() => "nan".to_owned(),
                v if v.is_infinite() => format!("{v}"),
                v => format!("{v:?}"),
            };
            let e = fail(&with(&v));
            assert_eq!(e.key, key, "{v}");
            assert!(e.problem.contains("is outside ["), "{}", e.problem);
        }
    }
    for (ms, taken) in [(0, false), (1, true), (10_000, true), (10_001, false)] {
        let limiter = format!("{{ threshold_db = -3.0, release_ms = {ms} }}");
        let text = format!("version = 1\n[eq]\nlimiter = {limiter}\n");
        if taken {
            assert_eq!(ok(&text).eq.unwrap().limiter.unwrap().release_ms, ms);
        } else {
            assert_eq!(fail(&text).key, "eq.limiter.release_ms");
        }
    }
}

#[test]
fn a_limiter_without_a_threshold_is_refused() {
    for limiter in ["limiter.release_ms = 50", "limiter = {}"] {
        let e = fail(&format!("version = 1\n[eq]\n{limiter}\n"));
        assert_eq!(
            (e.key.as_str(), e.problem.as_str()),
            ("eq.limiter.threshold_db", "required"),
            "{limiter}"
        );
    }
}

#[test]
fn a_filter_is_under_half_the_lowest_rate_in_use() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("eq.toml");
    let load = |freq: &str, rates: &str, set: Option<Vec<u32>>| {
        let text = format!(
            "version = 1\n[audio]\n{rates}\n[eq]\nfilters = [{{ type = \"notch\", freq_hz = 50 }}, \
             {{ type = \"lowpass\", freq_hz = {freq} }}]\n"
        );
        std::fs::write(&file, text).unwrap();
        let mut cli = Cli {
            config: Some(file.clone()),
            ..Cli::default()
        };
        cli.set.rates = set;
        load_with(&cli, &env())
    };
    let rates = "rates = [48000, 44100]";
    assert!(load("22049.9", rates, None).is_ok());
    let e = load("22050", rates, None).unwrap_err();
    assert_eq!(e.key, "eq.filters[1].freq_hz");
    assert_eq!(e.file.as_ref(), Some(&file));
    assert_eq!(
        e.problem,
        "22050 must be under half the lowest rate of audio.rates (44100)"
    );
    // The rates of the command line replace those of the file, both ways.
    assert!(load("22050", rates, Some(vec![48_000])).is_ok());
    let e = load("5000", rates, Some(vec![96_000, 8_000])).unwrap_err();
    assert_eq!(e.key, "eq.filters[1].freq_hz");
    assert!(load("100000", "", None).is_ok());
}

#[test]
fn a_mac_address_is_six_pairs_of_hex_digits() {
    for mac in [
        "ab:cd:ef:12:34",
        "ab:cd:ef:12:34:56:78",
        "zz:cd:ef:12:34:56",
        "abc:cd:ef:12:34:56",
        "a:cd:ef:12:34:56",
        "ab:cd:ef:12:34:5g",
    ] {
        let e = fail(&format!("version = 1\n[player]\nmac = \"{mac}\"\n"));
        assert_eq!(e.key, "player.mac", "{mac}");
    }
    let c = ok("version = 1\n[player]\nmac = \"00:1a:2B:3c:4D:5e\"\n");
    assert_eq!(c.player.mac.as_deref(), Some("00:1a:2B:3c:4D:5e"));
}

#[test]
fn paths_need_a_home_when_not_set() {
    let bare = Env::default();
    let e = parse("version = 1", None, &bare).unwrap_err();
    assert_eq!(e.key, "paths.data_dir");
    let e = parse("version = 1\n[paths]\ndata_dir = \"/d\"", None, &bare).unwrap_err();
    assert_eq!(e.key, "paths.cache_dir");
    let xdg = Env {
        xdg_data_home: Some("/x/data".into()),
        xdg_cache_home: Some("/x/cache".into()),
        ..Env::default()
    };
    let c = parse("version = 1", None, &xdg).unwrap();
    assert_eq!(
        (c.paths.data_dir, c.paths.cache_dir),
        ("/x/data/melosik".into(), "/x/cache/melosik".into())
    );
}

mod inputs {
    use super::*;

    fn input(control: &str, body: &str) -> Result<Inputs, ConfigError> {
        parse(
            &format!("version = 1\n[display]\n[inputs.{control}]\n{body}\n"),
            None,
            &env(),
        )
        .map(|c| c.inputs)
    }

    fn button(body: &str) -> ButtonInput {
        input("standby", body).unwrap().standby.unwrap()
    }

    fn knob(body: &str) -> KnobInput {
        input("knob", body).unwrap().knob.unwrap()
    }

    fn problem(control: &str, body: &str) -> (String, String) {
        let e = input(control, body).unwrap_err();
        (e.key, e.problem)
    }

    #[test]
    fn evdev_buttons_and_knob() {
        assert_eq!(
            button("source = \"evdev\"\ndevice = \"/dev/input/event1\"\ncode = \"KEY_POWER\""),
            ButtonInput::Evdev {
                device: DeviceRef::Path("/dev/input/event1".into()),
                code: "KEY_POWER".into()
            }
        );
        assert_eq!(
            button("source = \"evdev\"\ndevice_name = \"gpio-keys\"\ncode = \"BTN_0\""),
            ButtonInput::Evdev {
                device: DeviceRef::Name("gpio-keys".into()),
                code: "BTN_0".into()
            }
        );
        assert_eq!(
            knob("source = \"evdev\"\ndevice_name = \"rotary\"\naxis = \"REL_DIAL\""),
            KnobInput::Evdev {
                device: DeviceRef::Name("rotary".into()),
                axis: "REL_DIAL".into(),
                steps_per_notch: 1,
                reversed: false,
            }
        );
    }

    #[test]
    fn an_evdev_knob_takes_its_steps_and_direction() {
        let base = "source = \"evdev\"\ndevice = \"/d\"\naxis = \"REL_DIAL\"";
        for (keys, steps, reverse) in [
            ("", 1, false),
            ("\nreversed = true", 1, true),
            ("\nsteps_per_notch = 2", 2, false),
            ("\nsteps_per_notch = 2\nreversed = true", 2, true),
        ] {
            assert_eq!(
                knob(&format!("{base}{keys}")),
                KnobInput::Evdev {
                    device: DeviceRef::Path("/d".into()),
                    axis: "REL_DIAL".into(),
                    steps_per_notch: steps,
                    reversed: reverse,
                },
                "{keys}"
            );
        }
    }

    #[test]
    fn gpio_buttons_and_knob() {
        assert_eq!(
            button("source = \"gpio\"\nline_name = \"STANDBY\"\ndebounce_ms = 5"),
            ButtonInput::Gpio {
                chip: None,
                line: LineRef::Name("STANDBY".into()),
                active_low: false,
                debounce_ms: 5
            }
        );
        assert_eq!(
            knob(
                "source = \"gpio\"\nchip = \"/dev/gpiochip0\"\nline_a = 3\nline_b = \"B\"\nactive_low = true"
            ),
            KnobInput::Gpio {
                chip: Some("/dev/gpiochip0".into()),
                line_a: LineRef::Offset(3),
                line_b: LineRef::Name("B".into()),
                active_low: true,
                steps_per_notch: 4,
            }
        );
        assert_eq!(
            knob("source = \"gpio\"\nline_a = \"A\"\nline_b = \"B\"\nsteps_per_notch = 2"),
            KnobInput::Gpio {
                chip: None,
                line_a: LineRef::Name("A".into()),
                line_b: LineRef::Name("B".into()),
                active_low: false,
                steps_per_notch: 2
            }
        );
    }

    #[test]
    fn keyboard_buttons_and_knob() {
        assert_eq!(
            button("source = \"keyboard\"\nkey = \"P\""),
            ButtonInput::Keyboard { key: "P".into() }
        );
        assert!(button("source = \"keyboard\"\nkey = \"P\"").is_keyboard());
        assert!(!button("source = \"gpio\"\nline_name = \"X\"").is_keyboard());
        assert!(!knob("source = \"evdev\"\ndevice_name = \"r\"\naxis = \"REL_X\"").is_keyboard());
    }

    #[test]
    fn missing_or_foreign_keys_are_refused() {
        let cases = [
            (
                "snooze",
                "source = \"evdev\"\ncode = \"KEY_A\"",
                "inputs.snooze.device",
            ),
            (
                "snooze",
                "source = \"evdev\"\ndevice = \"/d\"\ndevice_name = \"n\"\ncode = \"KEY_A\"",
                "inputs.snooze.device",
            ),
            (
                "snooze",
                "source = \"evdev\"\ndevice = \"rel\"\ncode = \"KEY_A\"",
                "inputs.snooze.device",
            ),
            (
                "snooze",
                "source = \"evdev\"\ndevice = \"/d\"",
                "inputs.snooze.code",
            ),
            (
                "snooze",
                "source = \"evdev\"\ndevice = \"/d\"\ncode = \"A\"",
                "inputs.snooze.code",
            ),
            (
                "snooze",
                "source = \"evdev\"\ndevice = \"/d\"\naxis = \"REL_X\"",
                "inputs.snooze.axis",
            ),
            (
                "snooze",
                "source = \"gpio\"\nchip = \"c\"",
                "inputs.snooze.line",
            ),
            (
                "snooze",
                "source = \"gpio\"\nchip = \"c\"\nline = 1\nline_name = \"x\"",
                "inputs.snooze.line",
            ),
            (
                "snooze",
                "source = \"gpio\"\nline = 1",
                "inputs.snooze.chip",
            ),
            (
                "snooze",
                "source = \"gpio\"\nline = 1\nchip = \"c\"\nkey = \"S\"",
                "inputs.snooze.key",
            ),
            ("snooze", "source = \"keyboard\"", "inputs.snooze.key"),
            (
                "snooze",
                "source = \"evdev\"\ndevice = \"/d\"\ncode = \"KEY_A\"\nsteps_per_notch = 2",
                "inputs.snooze.steps_per_notch",
            ),
            (
                "snooze",
                "source = \"evdev\"\ndevice = \"/d\"\ncode = \"KEY_A\"\nreversed = true",
                "inputs.snooze.reversed",
            ),
            (
                "snooze",
                "source = \"gpio\"\nchip = \"c\"\nline = 1\nreversed = false",
                "inputs.snooze.reversed",
            ),
            (
                "snooze",
                "source = \"keyboard\"\nkey = \"S\"\nreversed = true",
                "inputs.snooze.reversed",
            ),
            (
                "knob",
                "source = \"evdev\"\ndevice = \"/d\"",
                "inputs.knob.axis",
            ),
            (
                "knob",
                "source = \"evdev\"\ndevice = \"/d\"\naxis = \"REL_DIAL\"\nsteps_per_notch = 0",
                "inputs.knob.steps_per_notch",
            ),
            (
                "knob",
                "source = \"gpio\"\nline_a = 1\nline_b = 2\nchip = \"c\"\nreversed = true",
                "inputs.knob.reversed",
            ),
            (
                "knob",
                "source = \"keyboard\"\nkeys = [\"Up\", \"Down\"]\nreversed = true",
                "inputs.knob.reversed",
            ),
            (
                "knob",
                "source = \"keyboard\"\nkeys = [\"Up\", \"Down\"]\nsteps_per_notch = 2",
                "inputs.knob.steps_per_notch",
            ),
            (
                "knob",
                "source = \"evdev\"\ndevice = \"/d\"\naxis = \"ABS_X\"",
                "inputs.knob.axis",
            ),
            (
                "knob",
                "source = \"evdev\"\ndevice = \"/d\"\ncode = \"KEY_A\"",
                "inputs.knob.code",
            ),
            (
                "knob",
                "source = \"gpio\"\nline_b = 1\nchip = \"c\"",
                "inputs.knob.line_a",
            ),
            (
                "knob",
                "source = \"gpio\"\nline_a = 1\nchip = \"c\"",
                "inputs.knob.line_b",
            ),
            (
                "knob",
                "source = \"gpio\"\nline_a = \"A\"\nline_b = 2",
                "inputs.knob.chip",
            ),
            (
                "knob",
                "source = \"gpio\"\nline_a = 1\nline_b = 2\nchip = \"c\"\nsteps_per_notch = 0",
                "inputs.knob.steps_per_notch",
            ),
            (
                "knob",
                "source = \"gpio\"\nline_a = 1\nline_b = 2\nchip = \"c\"\nline = 3",
                "inputs.knob.line",
            ),
            (
                "knob",
                "source = \"keyboard\"\nkeys = [\"Up\"]",
                "inputs.knob.keys",
            ),
            ("knob", "source = \"keyboard\"", "inputs.knob.keys"),
            (
                "knob",
                "source = \"keyboard\"\nkey = \"K\"",
                "inputs.knob.key",
            ),
        ];
        for (control, body, key) in cases {
            assert_eq!(problem(control, body).0, key, "{body}");
        }
        assert_eq!(
            problem(
                "snooze",
                "source = \"gpio\"\nchip = \"c\"\nline = 1\nkey = \"S\""
            )
            .1,
            "not used by source \"gpio\" here"
        );
        assert_eq!(
            problem(
                "knob",
                "source = \"evdev\"\ndevice = \"/d\"\naxis = \"REL_DIAL\"\nsteps_per_notch = 0"
            )
            .1,
            "must be at least 1"
        );
    }

    #[test]
    fn keyboard_controls_need_a_display() {
        for control in ["snooze", "standby", "knob_button"] {
            let e = parse(
                &format!("version = 1\n[inputs.{control}]\nsource = \"keyboard\"\nkey = \"S\"\n"),
                None,
                &env(),
            )
            .unwrap_err();
            assert_eq!(e.key, format!("inputs.{control}.source"));
        }
        let e = parse(
            "version = 1\n[inputs.knob]\nsource = \"keyboard\"\nkeys = [\"a\", \"b\"]\n",
            None,
            &env(),
        )
        .unwrap_err();
        assert_eq!(e.problem, "\"keyboard\" needs a [display] section");
        let gpio_only = "version = 1\n[inputs.knob_button]\nsource = \"gpio\"\nline_name = \"K\"\n";
        assert!(parse(gpio_only, None, &env()).is_ok());
    }
}

mod location {
    use super::*;

    fn write(dir: &Path, rel: &str, text: &str) -> PathBuf {
        let p = dir.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(&p, text).unwrap();
        p
    }

    #[test]
    fn a_missing_config_option_file_is_an_error() {
        let cli = parse_args(["--config".to_string(), "/nonexistent/x.toml".to_string()]).unwrap();
        let e = load_with(&cli, &env()).unwrap_err();
        assert!(
            e.to_string()
                .starts_with("melosik: config error: /nonexistent/x.toml: cannot read: "),
            "{e}"
        );
    }

    #[test]
    fn the_user_file_comes_before_the_system_file() {
        let dir = tempfile::tempdir().unwrap();
        let user = write(
            dir.path(),
            "xdg/melosik/melosik.toml",
            "version = 1\n[player]\nname = \"user\"\n",
        );
        let system = write(
            dir.path(),
            "etc/melosik.toml",
            "version = 1\n[player]\nname = \"system\"\n",
        );
        let env = Env {
            xdg_config_home: Some(dir.path().join("xdg")),
            system_config: system.clone(),
            ..env()
        };
        let c = load_with(&Cli::default(), &env).unwrap();
        assert_eq!(
            (c.file, c.player.name.as_deref()),
            (Some(user.clone()), Some("user"))
        );
        fs::remove_file(&user).unwrap();
        let c = load_with(&Cli::default(), &env).unwrap();
        assert_eq!(
            (c.file, c.player.name.as_deref()),
            (Some(system), Some("system"))
        );
    }

    #[test]
    fn the_user_file_defaults_to_the_home_config_directory() {
        let dir = tempfile::tempdir().unwrap();
        let file = write(dir.path(), ".config/melosik/melosik.toml", "version = 1\n");
        let env = Env {
            home: Some(dir.path().into()),
            ..env()
        };
        assert_eq!(load_with(&Cli::default(), &env).unwrap().file, Some(file));
    }

    #[test]
    fn the_config_option_wins_over_the_usual_places() {
        let dir = tempfile::tempdir().unwrap();
        write(
            dir.path(),
            ".config/melosik/melosik.toml",
            "version = 1\n[player]\nname = \"home\"\n",
        );
        let chosen = write(
            dir.path(),
            "other.toml",
            "version = 1\n[player]\nname = \"chosen\"\n",
        );
        let env = Env {
            home: Some(dir.path().into()),
            ..env()
        };
        let (cli, c) = load(["--config".to_string(), chosen.display().to_string()], &env).unwrap();
        assert_eq!(cli.config, Some(chosen));
        assert_eq!(c.player.name.as_deref(), Some("chosen"));
    }

    #[test]
    fn errors_of_the_command_line_come_out_of_load() {
        assert_eq!(
            load(["--bogus".to_string()], &env()).unwrap_err().key,
            "--bogus"
        );
    }
}

mod precedence {
    use super::*;

    const FILE: &str = r#"version = 1
[player]
name = "file"
mac = "00:00:00:00:00:01"
[server]
host = "file-host"
slimproto_port = 1
[audio]
output = "file-out"
alsa_buffer_ms = 1
alsa_periods = 1
stream_buffer_kb = 64
output_buffer_kb = 1
rates = [1]
mixer = "file-mixer"
realtime_priority = 1
close_idle_s = 1
resample = "off"
file_stamps = "/file/stamps.rec"
[display]
backend = "linuxkms"
size = "1x1"
scale = 1.0
[paths]
data_dir = "/file/data"
cache_dir = "/file/cache"
[log]
level = "error"
filter = "file=trace"
format = "text"
"#;

    fn with_file(args: &[&str], env: &Env) -> Config {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("m.toml");
        fs::write(&file, FILE).unwrap();
        let mut all = vec!["--config".to_string(), file.display().to_string()];
        all.extend(args.iter().map(|a| a.to_string()));
        load(all, env).unwrap().1
    }

    #[test]
    fn a_command_line_option_always_wins_over_the_file() {
        let c = with_file(
            &[
                "-n",
                "cli",
                "-m",
                "00:00:00:00:00:02",
                "-s",
                "cli-host:2",
                "-o",
                "cli-out",
                "-a",
                "2:2",
                "-b",
                "65:2",
                "-r",
                "2,3",
                "-V",
                "cli-mixer",
                "-p",
                "2",
                "-C",
                "2",
                "-R",
                "--backend",
                "winit",
                "--size",
                "2x2",
                "--scale",
                "2",
                "--data-dir",
                "/cli/data",
                "--cache-dir",
                "/cli/cache",
                "--log-level",
                "trace",
                "--log-format",
                "json",
                "--metrics",
            ],
            &env(),
        );
        assert_eq!(
            c.player,
            Player {
                name: Some("cli".into()),
                mac: Some("00:00:00:00:00:02".into())
            }
        );
        assert_eq!(
            (c.server.host.as_deref(), c.server.slimproto_port),
            (Some("cli-host"), 2)
        );
        let a = &c.audio;
        assert_eq!(a.output, "cli-out");
        assert_eq!(
            (
                a.alsa_buffer_ms,
                a.alsa_periods,
                a.stream_buffer_kb,
                a.output_buffer_kb
            ),
            (2, 2, 65, 2)
        );
        assert_eq!(a.rates, Some(vec![2, 3]));
        assert_eq!(
            (a.mixer.as_deref(), a.realtime_priority, a.close_idle_s),
            (Some("cli-mixer"), Some(2), Some(2))
        );
        assert_eq!(a.resample, Resample::Auto);
        let d = c.display.unwrap();
        assert_eq!(
            (d.backend, d.size, d.scale),
            (Backend::Winit, Some((2, 2)), Some(2.0))
        );
        assert_eq!(
            (c.paths.data_dir, c.paths.cache_dir),
            ("/cli/data".into(), "/cli/cache".into())
        );
        assert_eq!(
            (c.log.level, c.log.format, c.log.metrics),
            (Level::Trace, LogFormat::Json, true)
        );
    }

    #[test]
    fn without_options_the_file_values_stay() {
        let c = with_file(&[], &env());
        assert_eq!(c.player.name.as_deref(), Some("file"));
        assert_eq!(c.server.slimproto_port, 1);
        assert_eq!(c.audio.rates, Some(vec![1]));
        assert_eq!(c.audio.resample, Resample::Off);
        assert_eq!(
            c.audio.file_stamps.as_deref(),
            Some(std::path::Path::new("/file/stamps.rec"))
        );
        assert_eq!(c.display.unwrap().backend, Backend::Linuxkms);
        assert_eq!(
            (c.log.level, c.log.filter.as_deref(), c.log.metrics),
            (Level::Error, Some("file=trace"), false)
        );
    }

    #[test]
    fn the_environment_wins_over_the_file_and_loses_to_the_command_line() {
        let env = Env {
            slint_backend: Some("winit".into()),
            melosik_log: Some("env=debug".into()),
            ..env()
        };
        let c = with_file(&[], &env);
        assert_eq!(c.display.unwrap().backend, Backend::Auto);
        assert_eq!(c.log.filter.as_deref(), Some("env=debug"));
        let c = with_file(&["--backend", "linuxkms"], &env);
        assert_eq!(c.display.unwrap().backend, Backend::Linuxkms);
        let headless = load_with(
            &Cli::default(),
            &Env {
                slint_backend: Some("x".into()),
                ..Env::default()
            },
        );
        assert!(headless.is_err(), "no HOME: the defaults have no data dir");
    }

    #[test]
    fn headless_drops_the_display_and_display_options_add_one() {
        assert_eq!(
            with_file(&["--headless", "--backend", "winit"], &env()).display,
            None
        );
        let (_, c) = load(
            [
                "--size".to_string(),
                "300x200".to_string(),
                "--headless".to_string(),
            ],
            &env(),
        )
        .unwrap();
        assert_eq!(c.display, None);
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("m.toml");
        fs::write(&file, "version = 1\n").unwrap();
        let args = |extra: &str| {
            vec![
                "--config".to_string(),
                file.display().to_string(),
                extra.to_string(),
                "1.5".to_string(),
            ]
        };
        let (_, c) = load(args("--scale"), &env()).unwrap();
        assert_eq!(
            c.display,
            Some(Display {
                scale: Some(1.5),
                ..Display::default()
            })
        );
    }
}

#[test]
fn the_environment_is_read_once() {
    let vars = |name: &str| -> Option<OsString> {
        match name {
            "HOME" => Some("/home/me".into()),
            "XDG_CONFIG_HOME" => Some("relative".into()),
            "XDG_DATA_HOME" => Some("/data".into()),
            "SLINT_BACKEND" => Some("".into()),
            "MELOSIK_LOG" => Some("debug".into()),
            _ => None,
        }
    };
    let env = Env::from_vars(vars);
    assert_eq!(env.home, Some("/home/me".into()));
    assert_eq!(
        env.xdg_config_home, None,
        "a relative XDG directory is ignored"
    );
    assert_eq!(env.xdg_data_home, Some("/data".into()));
    assert_eq!(
        (env.slint_backend, env.melosik_log.as_deref()),
        (None, Some("debug"))
    );
    assert_eq!(
        env.system_config,
        PathBuf::from("/etc/melosik/melosik.toml")
    );
    assert_eq!(Env::from_process().system_config, env.system_config);
}

#[test]
fn the_version_file_is_an_optional_path() {
    let c = ok("version = 1\n[system]\nversion_file = \"/etc/melosik/version\"\n");
    let file = Some("/etc/melosik/version".into());
    assert_eq!(c.system.version_file, file);
}

#[test]
fn the_floors_themselves_are_accepted() {
    let c = ok("version = 1\n[audio]\nstream_buffer_kb = 64\n[system]\nwatchdog_s = 3\n");
    assert_eq!(c.audio.stream_buffer_kb, 64);
    assert_eq!(c.system.watchdog_s, 3);
    assert_eq!(
        fail("version = 1\n[audio]\nstream_buffer_kb = 63\n").problem,
        "63 must be at least 64"
    );
    assert_eq!(
        fail("version = 1\n[system]\nwatchdog_s = 2\n").problem,
        "2 must be at least 3"
    );
}
