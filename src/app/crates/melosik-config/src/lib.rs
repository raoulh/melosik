//! Config file, command-line options and state files. The contract is docs/software/config.md.

mod cli;
mod error;
mod inputs;
mod schema;
pub mod store;

use std::ffi::OsString;
use std::path::{Path, PathBuf};

pub use cli::{Action, Cli, Overrides, USAGE, parse_args};
pub use error::ConfigError;
pub use inputs::{ButtonInput, DeviceRef, Inputs, KnobInput, LineRef};
pub use schema::{
    Alarm, Audio, Backend, Backlight, Battery, BatteryScale, CurrentSign, Equalizer, Filter,
    FilterKind, Level, LightSensor, Limiter, Log, LogFormat, Network, Night, Player, Resample, Rtc,
    Server, System, TimeOfDay, Ui,
};

use schema::{RawBattery, RawConfig, RawDisplay, RawPaths};

/// Printed by `--print-default-config`, and the config used when no file is found.
pub const DEFAULT_CONFIG: &str = r#"version = 1

[display]
backend = "auto"
size = "720x720"

[inputs.snooze]
source = "keyboard"
key = "S"

[inputs.standby]
source = "keyboard"
key = "P"

[inputs.knob]
source = "keyboard"
keys = ["Up", "Down"]

[inputs.knob_button]
source = "keyboard"
key = "Return"
"#;

const SYSTEM_CONFIG: &str = "/etc/melosik/melosik.toml";

/// What the process environment brings, gathered once so that the loader stays testable.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Env {
    pub home: Option<PathBuf>,
    pub xdg_config_home: Option<PathBuf>,
    pub xdg_data_home: Option<PathBuf>,
    pub xdg_cache_home: Option<PathBuf>,
    pub slint_backend: Option<String>,
    pub melosik_log: Option<String>,
    /// Last file looked for before the built-in defaults.
    pub system_config: PathBuf,
}

impl Env {
    pub fn from_process() -> Self {
        Self::from_vars(|name| std::env::var_os(name))
    }

    fn from_vars(var: impl Fn(&str) -> Option<OsString>) -> Self {
        // XDG says a relative value must be ignored; an empty one means unset.
        let dir = |name: &str| var(name).map(PathBuf::from).filter(|p| p.is_absolute());
        let text = |name: &str| {
            var(name)
                .and_then(|v| v.into_string().ok())
                .filter(|v| !v.is_empty())
        };
        Self {
            home: dir("HOME"),
            xdg_config_home: dir("XDG_CONFIG_HOME"),
            xdg_data_home: dir("XDG_DATA_HOME"),
            xdg_cache_home: dir("XDG_CACHE_HOME"),
            slint_backend: text("SLINT_BACKEND"),
            melosik_log: text("MELOSIK_LOG"),
            system_config: SYSTEM_CONFIG.into(),
        }
    }

    fn xdg(&self, set: &Option<PathBuf>, fallback: &str) -> Option<PathBuf> {
        set.clone()
            .or_else(|| self.home.as_ref().map(|h| h.join(fallback)))
            .map(|d| d.join("melosik"))
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Display {
    pub backend: Backend,
    pub size: Option<(u32, u32)>,
    pub fullscreen: bool,
    pub diagonal_mm: Option<f64>,
    pub scale: Option<f64>,
    pub rotation: u16,
}

impl Default for Display {
    fn default() -> Self {
        Self {
            backend: Backend::Auto,
            size: None,
            fullscreen: false,
            diagonal_mm: None,
            scale: None,
            rotation: 0,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Paths {
    pub data_dir: PathBuf,
    pub cache_dir: PathBuf,
    pub cover_cache_mb: u32,
    /// Exists when `data_dir` is a stand-in whose content is lost at the next restart.
    pub data_unavailable: Option<PathBuf>,
    /// Exists when files of `data_dir` may have been lost by a repair before this start.
    pub data_repaired: Option<PathBuf>,
}

/// The loaded config. A hardware section that is `None` disables its feature.
#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    /// The file read, `None` for the built-in defaults.
    pub file: Option<PathBuf>,
    pub player: Player,
    pub server: Server,
    pub audio: Audio,
    pub alarm: Alarm,
    pub night: Night,
    pub eq: Option<Equalizer>,
    pub display: Option<Display>,
    pub backlight: Option<Backlight>,
    pub light_sensor: Option<LightSensor>,
    pub battery: Option<Battery>,
    pub rtc: Option<Rtc>,
    pub network: Network,
    pub inputs: Inputs,
    pub paths: Paths,
    pub ui: Ui,
    pub log: Log,
    pub system: System,
}

/// Parses the arguments, then loads the config they point to.
pub fn load<I: IntoIterator<Item = String>>(
    args: I,
    env: &Env,
) -> Result<(Cli, Config), ConfigError> {
    let cli = parse_args(args)?;
    let config = load_with(&cli, env)?;
    Ok((cli, config))
}

/// Precedence, highest first: command line, environment, file, built-in default.
pub fn load_with(cli: &Cli, env: &Env) -> Result<Config, ConfigError> {
    let mut config = match locate(cli, env) {
        Some(file) => {
            let text = std::fs::read_to_string(&file).map_err(|e| {
                ConfigError::key(Some(file.clone()), "", format!("cannot read: {e}"))
            })?;
            parse(&text, Some(file), env)?
        }
        None => parse(DEFAULT_CONFIG, None, env)?,
    };
    apply_env(&mut config, env);
    apply_cli(&mut config, &cli.set);
    // Not in `parse`: `-r` may replace the rates of the file.
    check_eq_under_half_rate(&config)?;
    Ok(config)
}

fn check_eq_under_half_rate(c: &Config) -> Result<(), ConfigError> {
    let lowest = c.audio.rates.iter().flatten().min();
    let (Some(eq), Some(&lowest)) = (&c.eq, lowest) else {
        return Ok(());
    };
    for (i, f) in eq.filters.iter().enumerate() {
        if f.freq_hz * 2.0 >= f64::from(lowest) {
            return Err(ConfigError::key(
                c.file.clone(),
                &format!("eq.filters[{i}].freq_hz"),
                format!(
                    "{} must be under half the lowest rate of audio.rates ({lowest})",
                    f.freq_hz
                ),
            ));
        }
    }
    Ok(())
}

fn locate(cli: &Cli, env: &Env) -> Option<PathBuf> {
    if let Some(file) = &cli.config {
        return Some(file.clone());
    }
    let user = env
        .xdg(&env.xdg_config_home, ".config")
        .map(|d| d.join("melosik.toml"));
    user.into_iter()
        .chain([env.system_config.clone()])
        .find(|p| p.is_file())
}

/// Parses and checks a config text; `file` only names it in the errors.
pub fn parse(text: &str, file: Option<PathBuf>, env: &Env) -> Result<Config, ConfigError> {
    let raw = deserialize(text, &file)?;
    resolve(raw, file, env)
}

fn deserialize(text: &str, file: &Option<PathBuf>) -> Result<RawConfig, ConfigError> {
    let located = |e: &toml::de::Error, key: String, problem: String| ConfigError {
        file: file.clone(),
        position: e.span().map(|s| position(text, s.start)),
        key,
        problem,
    };
    let de = toml::Deserializer::parse(text)
        .map_err(|e| located(&e, String::new(), e.message().to_owned()))?;
    serde_path_to_error::deserialize(de).map_err(|e| {
        let path = e.path().to_string();
        let path = if path == "." { String::new() } else { path };
        let (key, problem) = describe(path, e.inner().message());
        located(e.inner(), key, problem)
    })
}

/// Rewrites serde's messages in the contract's words, naming the faulty key itself.
fn describe(path: String, message: &str) -> (String, String) {
    // The path already ends with the field name when serde_path_to_error saw the key.
    let join = |name: &str| {
        if path == name || path.ends_with(&format!(".{name}")) {
            path.clone()
        } else if path.is_empty() {
            name.to_owned()
        } else {
            format!("{path}.{name}")
        }
    };
    let quoted = |rest: &str| rest.split('`').nth(1).unwrap_or_default().to_owned();
    if let Some(rest) = message.strip_prefix("unknown field ") {
        (join(&quoted(rest)), "unknown key".into())
    } else if let Some(rest) = message.strip_prefix("missing field ") {
        (join(&quoted(rest)), "required".into())
    } else {
        (
            path,
            message
                .replace("unknown variant", "unknown value")
                .replace('`', "\""),
        )
    }
}

/// 1-based line and column (in characters) of a byte offset.
fn position(text: &str, offset: usize) -> (usize, usize) {
    let before = &text[..offset.min(text.len())];
    let line_start = before.rfind('\n').map_or(0, |i| i + 1);
    (
        before.matches('\n').count() + 1,
        before[line_start..].chars().count() + 1,
    )
}

fn resolve(raw: RawConfig, file: Option<PathBuf>, env: &Env) -> Result<Config, ConfigError> {
    let err = |key: &str, problem: String| ConfigError::key(file.clone(), key, problem);
    match raw.version {
        Some(1) => {}
        Some(v) => {
            return Err(err(
                "version",
                format!("unsupported version {v}, expected 1"),
            ));
        }
        None => return Err(err("version", "required, expected 1".into())),
    }
    if let Some(mac) = &raw.player.mac {
        check_mac(mac).map_err(|p| err("player.mac", p))?;
    }
    if let Some(p) = raw.audio.realtime_priority {
        in_range(u32::from(p), 1, 99).map_err(|e| err("audio.realtime_priority", e))?;
    }
    at_least(raw.audio.stream_buffer_kb, MIN_STREAM_BUFFER_KB)
        .map_err(|e| err("audio.stream_buffer_kb", e))?;
    if let Some(p) = &raw.audio.file_stamps {
        must_be_absolute(p).map_err(|e| err("audio.file_stamps", e))?;
    }
    in_range(raw.audio.output_delay_ms, 0, MAX_OUTPUT_DELAY_MS)
        .map_err(|e| err("audio.output_delay_ms", e))?;
    if let Some(port) = &raw.audio.status_port {
        must_be_absolute(port).map_err(|e| err("audio.status_port", e))?;
    }
    in_range(u32::from(raw.alarm.volume), 0, 100).map_err(|e| err("alarm.volume", e))?;
    at_least(raw.alarm.snooze_min, 1).map_err(|e| err("alarm.snooze_min", e))?;
    at_least(raw.alarm.ring_max_min, 1).map_err(|e| err("alarm.ring_max_min", e))?;
    if let Some(sound) = &raw.alarm.sound {
        must_be_absolute(sound).map_err(|e| err("alarm.sound", e))?;
    }
    night(&raw.night, &err)?;
    if let Some(b) = &raw.backlight {
        must_be_absolute(&b.path).map_err(|e| err("backlight.path", e))?;
        in_range(u32::from(b.min_percent), 0, 100).map_err(|e| err("backlight.min_percent", e))?;
        if raw.night.max_percent < b.min_percent {
            return Err(err(
                "night.max_percent",
                format!(
                    "{} is below backlight.min_percent ({})",
                    raw.night.max_percent, b.min_percent
                ),
            ));
        }
    }
    if let Some(l) = &raw.light_sensor {
        must_be_absolute(&l.path).map_err(|e| err("light_sensor.path", e))?;
        // A shorter period would keep the single core busy for a reading that changes slowly.
        at_least(l.poll_ms, 100).map_err(|e| err("light_sensor.poll_ms", e))?;
    }
    if let Some(eq) = &raw.eq {
        for (i, f) in eq.filters.iter().enumerate() {
            for (name, value, (min, max)) in [
                ("freq_hz", f.freq_hz, EQ_FREQ_HZ),
                ("q", f.q, EQ_Q),
                ("gain_db", f.gain_db, EQ_GAIN_DB),
            ] {
                between(value, min, max).map_err(|e| err(&format!("eq.filters[{i}].{name}"), e))?;
            }
        }
        let (min, max) = EQ_GAIN_DB;
        between(eq.preamp_db, min, max).map_err(|e| err("eq.preamp_db", e))?;
        if let Some(l) = &eq.limiter {
            let (min, max) = EQ_THRESHOLD_DB;
            between(l.threshold_db, min, max).map_err(|e| err("eq.limiter.threshold_db", e))?;
            in_range(l.release_ms, 1, 10_000).map_err(|e| err("eq.limiter.release_ms", e))?;
        }
    }
    let battery = raw.battery.map(|b| battery(b, &err)).transpose()?;
    if let Some(r) = &raw.rtc {
        must_be_absolute(&r.device).map_err(|e| err("rtc.device", e))?;
    }
    if let Some(p) = &raw.network.wpa_socket {
        must_be_absolute(p).map_err(|e| err("network.wpa_socket", e))?;
    }
    if let Some(name) = &raw.network.wired {
        must_be_an_interface(name).map_err(|e| err("network.wired", e))?;
    }
    at_least(raw.log.metrics_interval_s, 1).map_err(|e| err("log.metrics_interval_s", e))?;
    at_least(raw.system.watchdog_s, MIN_WATCHDOG_S).map_err(|e| err("system.watchdog_s", e))?;
    if let Some(file) = &raw.system.version_file {
        must_be_absolute(file).map_err(|e| err("system.version_file", e))?;
    }
    let display = raw.display.map(|d| display(d, &err)).transpose()?;
    let inputs = inputs::resolve(raw.inputs, &file)?;
    if display.is_none() {
        let keyboard = [
            (
                "snooze",
                inputs.snooze.as_ref().is_some_and(ButtonInput::is_keyboard),
            ),
            (
                "standby",
                inputs
                    .standby
                    .as_ref()
                    .is_some_and(ButtonInput::is_keyboard),
            ),
            (
                "knob",
                inputs.knob.as_ref().is_some_and(KnobInput::is_keyboard),
            ),
            (
                "knob_button",
                inputs
                    .knob_button
                    .as_ref()
                    .is_some_and(ButtonInput::is_keyboard),
            ),
        ];
        if let Some((name, _)) = keyboard.iter().find(|(_, k)| *k) {
            return Err(err(
                &format!("inputs.{name}.source"),
                "\"keyboard\" needs a [display] section".into(),
            ));
        }
    }
    let paths = paths(raw.paths, env, &err)?;
    Ok(Config {
        file: file.clone(),
        player: raw.player,
        server: raw.server,
        audio: raw.audio,
        alarm: raw.alarm,
        night: raw.night,
        eq: raw.eq,
        display,
        backlight: raw.backlight,
        light_sensor: raw.light_sensor,
        battery,
        rtc: raw.rtc,
        network: raw.network,
        inputs,
        paths,
        ui: raw.ui,
        log: raw.log,
        system: raw.system,
    })
}

fn night(n: &Night, err: &impl Fn(&str, String) -> ConfigError) -> Result<(), ConfigError> {
    let (min, max) = LUX;
    between(n.dark_lux, min, max).map_err(|e| err("night.dark_lux", e))?;
    between(n.light_lux, min, max).map_err(|e| err("night.light_lux", e))?;
    if n.light_lux <= n.dark_lux {
        return Err(err(
            "night.light_lux",
            format!("{} must be above dark_lux ({})", n.light_lux, n.dark_lux),
        ));
    }
    between(n.bright_lux, min, max).map_err(|e| err("night.bright_lux", e))?;
    if n.bright_lux <= n.light_lux {
        return Err(err(
            "night.bright_lux",
            format!("{} must be above light_lux ({})", n.bright_lux, n.light_lux),
        ));
    }
    in_range(n.hold_s, 1, 3600).map_err(|e| err("night.hold_s", e))?;
    in_range(n.idle_s, 5, 3600).map_err(|e| err("night.idle_s", e))?;
    in_range(u32::from(n.max_percent), 1, 100).map_err(|e| err("night.max_percent", e))
}

fn battery(
    b: RawBattery,
    err: &impl Fn(&str, String) -> ConfigError,
) -> Result<Battery, ConfigError> {
    if b.hwmon_name.is_empty() {
        return Err(err("battery.hwmon_name", "must not be empty".into()));
    }
    let scale = battery_scale(&b, err)?;
    at_least(b.poll_s, 1).map_err(|e| err("battery.poll_s", e))?;
    in_range(b.low_percent.into(), 1, 50).map_err(|e| err("battery.low_percent", e))?;
    in_range(b.low_light_percent.into(), 5, 100)
        .map_err(|e| err("battery.low_light_percent", e))?;
    Ok(Battery {
        hwmon_name: b.hwmon_name,
        voltage: b.voltage,
        current: b.current,
        current_sign: b.current_sign,
        scale,
        poll_s: b.poll_s,
        low_percent: b.low_percent,
        low_light_percent: b.low_light_percent,
        in_settings: b.in_settings,
    })
}

fn battery_scale(
    b: &RawBattery,
    err: &impl Fn(&str, String) -> ConfigError,
) -> Result<BatteryScale, ConfigError> {
    let Some(curve) = &b.curve_mv else {
        return match (b.empty_mv, b.full_mv) {
            (Some(empty_mv), Some(full_mv)) if empty_mv < full_mv => {
                Ok(BatteryScale::Line { empty_mv, full_mv })
            }
            (Some(empty_mv), Some(full_mv)) => Err(err(
                "battery.full_mv",
                format!("{full_mv} must be above empty_mv ({empty_mv})"),
            )),
            (Some(_), None) => Err(err("battery.full_mv", "is needed with empty_mv".into())),
            (None, Some(_)) => Err(err("battery.empty_mv", "is needed with full_mv".into())),
            (None, None) => Err(err(
                "battery.curve_mv",
                "is needed, or empty_mv and full_mv in its place".into(),
            )),
        };
    };
    for (key, set) in [
        ("battery.empty_mv", b.empty_mv),
        ("battery.full_mv", b.full_mv),
    ] {
        if set.is_some() {
            return Err(err(key, "cannot be given with curve_mv".into()));
        }
    }
    let curve = <[u32; 11]>::try_from(curve.as_slice()).map_err(|_| {
        err(
            "battery.curve_mv",
            format!("{} voltages, it takes 11: at 0, 10, … 100 %", curve.len()),
        )
    })?;
    if let Some(pair) = curve.windows(2).find(|pair| pair[0] >= pair[1]) {
        return Err(err(
            "battery.curve_mv",
            format!("{} must be above {}, the one before it", pair[1], pair[0]),
        ));
    }
    Ok(BatteryScale::Curve(curve))
}

fn display(
    d: RawDisplay,
    err: &impl Fn(&str, String) -> ConfigError,
) -> Result<Display, ConfigError> {
    if ![0, 90, 180, 270].contains(&d.rotation) {
        return Err(err(
            "display.rotation",
            format!("{} is not one of 0, 90, 180, 270", d.rotation),
        ));
    }
    let size = d
        .size
        .as_deref()
        .map(parse_size)
        .transpose()
        .map_err(|e| err("display.size", e))?;
    let scale = d
        .scale
        .map(check_scale)
        .transpose()
        .map_err(|e| err("display.scale", e))?;
    Ok(Display {
        backend: d.backend,
        size,
        fullscreen: d.fullscreen,
        diagonal_mm: d.diagonal_mm,
        scale,
        rotation: d.rotation,
    })
}

fn paths(
    p: RawPaths,
    env: &Env,
    err: &impl Fn(&str, String) -> ConfigError,
) -> Result<Paths, ConfigError> {
    let dir = |key: &str, set: Option<PathBuf>, default: Option<PathBuf>| match set {
        Some(d) => must_be_absolute(&d).map(|()| d).map_err(|e| err(key, e)),
        None => default.ok_or_else(|| {
            err(
                key,
                "no default without HOME or XDG variables; set it".into(),
            )
        }),
    };
    Ok(Paths {
        data_dir: dir(
            "paths.data_dir",
            p.data_dir,
            env.xdg(&env.xdg_data_home, ".local/share"),
        )?,
        cache_dir: dir(
            "paths.cache_dir",
            p.cache_dir,
            env.xdg(&env.xdg_cache_home, ".cache"),
        )?,
        cover_cache_mb: p.cover_cache_mb,
        data_unavailable: p
            .data_unavailable
            .map(|p| must_be_absolute(&p).map(|()| p))
            .transpose()
            .map_err(|e| err("paths.data_unavailable", e))?,
        data_repaired: p
            .data_repaired
            .map(|p| must_be_absolute(&p).map(|()| p))
            .transpose()
            .map_err(|e| err("paths.data_repaired", e))?,
    })
}

fn apply_env(c: &mut Config, env: &Env) {
    if env.slint_backend.is_some()
        && let Some(d) = &mut c.display
    {
        d.backend = Backend::Auto;
    }
    if let Some(filter) = &env.melosik_log {
        c.log.filter = Some(filter.clone());
    }
}

fn apply_cli(c: &mut Config, o: &Overrides) {
    fn set<T: Clone>(target: &mut T, value: &Option<T>) {
        if let Some(v) = value {
            *target = v.clone();
        }
    }
    fn set_opt<T: Clone>(target: &mut Option<T>, value: &Option<T>) {
        if value.is_some() {
            target.clone_from(value);
        }
    }
    set_opt(&mut c.player.name, &o.name);
    set_opt(&mut c.player.mac, &o.mac);
    set_opt(&mut c.server.host, &o.host);
    set(&mut c.server.slimproto_port, &o.slimproto_port);
    set(&mut c.audio.output, &o.output);
    set(&mut c.audio.alsa_buffer_ms, &o.alsa_buffer_ms);
    set(&mut c.audio.alsa_periods, &o.alsa_periods);
    set(&mut c.audio.stream_buffer_kb, &o.stream_buffer_kb);
    set(&mut c.audio.output_buffer_kb, &o.output_buffer_kb);
    set_opt(&mut c.audio.rates, &o.rates);
    set_opt(&mut c.audio.realtime_priority, &o.realtime_priority);
    set_opt(&mut c.audio.mixer, &o.mixer);
    set_opt(&mut c.audio.close_idle_s, &o.close_idle_s);
    set(&mut c.audio.resample, &o.resample);
    set(&mut c.paths.data_dir, &o.data_dir);
    set(&mut c.paths.cache_dir, &o.cache_dir);
    set(&mut c.log.level, &o.log_level);
    set(&mut c.log.format, &o.log_format);
    c.log.metrics |= o.metrics;
    if o.headless {
        c.display = None;
    } else if o.backend.is_some() || o.size.is_some() || o.scale.is_some() {
        // A display option asks for a UI even when the file has no [display].
        let d = c.display.get_or_insert_with(Display::default);
        set(&mut d.backend, &o.backend);
        set_opt(&mut d.size, &o.size);
        set_opt(&mut d.scale, &o.scale);
    }
}

pub(crate) fn check_mac(mac: &str) -> Result<String, String> {
    let parts: Vec<&str> = mac.split(':').collect();
    if parts.len() == 6
        && parts
            .iter()
            .all(|p| p.len() == 2 && p.chars().all(|c| c.is_ascii_hexdigit()))
    {
        Ok(mac.to_ascii_lowercase())
    } else {
        Err(format!(
            "\"{mac}\" is not a MAC address like ab:cd:ef:12:34:56"
        ))
    }
}

pub(crate) fn parse_size(size: &str) -> Result<(u32, u32), String> {
    let bad = || format!("\"{size}\" is not a size like 720x720");
    let (w, h) = size.split_once('x').ok_or_else(bad)?;
    match (w.parse(), h.parse()) {
        (Ok(w), Ok(h)) if w > 0 && h > 0 => Ok((w, h)),
        _ => Err(bad()),
    }
}

pub(crate) fn check_scale(scale: f64) -> Result<f64, String> {
    if (0.5..=3.0).contains(&scale) {
        Ok(scale)
    } else {
        Err(format!("{scale:?} is outside [0.5, 3]"))
    }
}

fn in_range(v: u32, min: u32, max: u32) -> Result<(), String> {
    if (min..=max).contains(&v) {
        Ok(())
    } else {
        Err(format!("{v} is outside [{min}, {max}]"))
    }
}

/// A smaller stream buffer underruns: a full ring must outlast the stream's 100 ms
/// recheck, and 8 KiB of FLAC hold only about 80 ms. 64 KiB hold over 200 ms at 24/96.
pub const MIN_STREAM_BUFFER_KB: u32 = 64;
/// More is a unit mistaken, and would start every stream of a sync group far too early.
pub const MAX_OUTPUT_DELAY_MS: u32 = 500;
/// The beats tick once a second: below three missed beats, a busy second would stop the app.
pub const MIN_WATCHDOG_S: u32 = 3;

pub(crate) fn at_least(v: u32, min: u32) -> Result<(), String> {
    if v >= min {
        Ok(())
    } else {
        Err(format!("{v} must be at least {min}"))
    }
}

/// The upper bound is that of the highest rate, 768 kHz: half the rate in use is a tighter one.
const EQ_FREQ_HZ: (f64, f64) = (1.0, 384_000.0);
/// Past the upper bound, a filter rings for seconds after the sound.
const EQ_Q: (f64, f64) = (0.1, 100.0);
const EQ_GAIN_DB: (f64, f64) = (-24.0, 24.0);
const EQ_THRESHOLD_DB: (f64, f64) = (-60.0, 0.0);
/// The upper bound is direct sunlight.
const LUX: (f64, f64) = (0.0, 120_000.0);

/// Refuses a NaN, which TOML can write.
fn between(v: f64, min: f64, max: f64) -> Result<(), String> {
    if (min..=max).contains(&v) {
        Ok(())
    } else {
        Err(format!("{v} is outside [{min}, {max}]"))
    }
}

/// The rules of the kernel: the name also becomes a folder of `/sys/class/net`.
fn must_be_an_interface(name: &str) -> Result<(), String> {
    let forbidden = |c: char| c == '/' || c == ':' || c == '\0' || c.is_whitespace();
    if name.is_empty() || name.len() > 15 || matches!(name, "." | "..") || name.contains(forbidden)
    {
        return Err(format!("{name:?} is not an interface name"));
    }
    Ok(())
}

fn must_be_absolute(p: &Path) -> Result<(), String> {
    if p.is_absolute() {
        Ok(())
    } else {
        Err(format!("\"{}\" must be an absolute path", p.display()))
    }
}

#[cfg(test)]
mod tests;
