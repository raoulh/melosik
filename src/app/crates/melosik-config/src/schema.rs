//! Sections of the config file as serde reads them. The sections that need no checking beyond
//! their types are also the public config types.

use std::path::PathBuf;

use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RawConfig {
    pub version: Option<i64>,
    #[serde(default)]
    pub player: Player,
    #[serde(default)]
    pub server: Server,
    #[serde(default)]
    pub audio: Audio,
    #[serde(default)]
    pub alarm: Alarm,
    #[serde(default)]
    pub night: Night,
    pub eq: Option<Equalizer>,
    pub display: Option<RawDisplay>,
    pub backlight: Option<Backlight>,
    pub light_sensor: Option<LightSensor>,
    pub battery: Option<RawBattery>,
    pub rtc: Option<Rtc>,
    #[serde(default)]
    pub network: Network,
    #[serde(default)]
    pub inputs: RawInputs,
    #[serde(default)]
    pub paths: RawPaths,
    #[serde(default)]
    pub ui: Ui,
    #[serde(default)]
    pub log: Log,
    #[serde(default)]
    pub system: System,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Player {
    pub name: Option<String>,
    pub mac: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Server {
    pub host: Option<String>,
    pub slimproto_port: u16,
    pub http_port: u16,
}

impl Default for Server {
    fn default() -> Self {
        Self {
            host: None,
            slimproto_port: 3483,
            http_port: 9000,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Audio {
    pub output: String,
    pub alsa_buffer_ms: u32,
    pub alsa_periods: u32,
    pub stream_buffer_kb: u32,
    pub output_buffer_kb: u32,
    pub rates: Option<Vec<u32>>,
    pub mixer: Option<String>,
    pub realtime_priority: Option<u8>,
    pub close_idle_s: Option<u32>,
    pub resample: Resample,
    pub file_stamps: Option<PathBuf>,
    pub output_delay_ms: u32,
    pub status_port: Option<PathBuf>,
}

impl Default for Audio {
    fn default() -> Self {
        Self {
            output: "default".into(),
            alsa_buffer_ms: 40,
            alsa_periods: 4,
            stream_buffer_kb: 2048,
            output_buffer_kb: 3445,
            rates: None,
            mixer: None,
            realtime_priority: None,
            close_idle_s: None,
            resample: Resample::Auto,
            file_stamps: None,
            output_delay_ms: 0,
            status_port: None,
        }
    }
}

/// `auto` converts a track whose rate is not in `rates` to the nearest one; `off` refuses it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Resample {
    #[default]
    Auto,
    Off,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Alarm {
    pub sound: Option<PathBuf>,
    pub fallback_delay_s: u32,
    pub catch_up_max_min: u32,
    pub snooze_min: u32,
    pub ring_max_min: u32,
    pub volume: u8,
}

impl Default for Alarm {
    fn default() -> Self {
        Self {
            sound: None,
            fallback_delay_s: 30,
            catch_up_max_min: 10,
            snooze_min: 9,
            ring_max_min: 60,
            volume: 50,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Night {
    pub dark_lux: f64,
    pub light_lux: f64,
    /// The light of a bright room, where the screen reaches its day level.
    pub bright_lux: f64,
    pub hold_s: u32,
    pub from: TimeOfDay,
    pub to: TimeOfDay,
    pub idle_s: u32,
    pub max_percent: u8,
}

impl Default for Night {
    fn default() -> Self {
        Self {
            dark_lux: 2.0,
            light_lux: 6.0,
            bright_lux: 200.0,
            hold_s: 30,
            from: TimeOfDay { minutes: 22 * 60 },
            to: TimeOfDay { minutes: 7 * 60 },
            idle_s: 60,
            max_percent: 20,
        }
    }
}

/// A local wall clock time, written "HH:MM".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(try_from = "String")]
pub struct TimeOfDay {
    /// Since midnight.
    pub minutes: u16,
}

impl TryFrom<String> for TimeOfDay {
    type Error = String;

    fn try_from(text: String) -> Result<Self, String> {
        let two = |s: &str, below: u16| {
            let digits = s.len() == 2 && s.bytes().all(|b| b.is_ascii_digit());
            s.parse::<u16>().ok().filter(|v| digits && *v < below)
        };
        text.split_once(':')
            .and_then(|(h, m)| Some(two(h, 24)? * 60 + two(m, 60)?))
            .map(|minutes| Self { minutes })
            .ok_or_else(|| format!("\"{text}\" is not a time, expected \"HH:MM\""))
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Equalizer {
    #[serde(default)]
    pub filters: Vec<Filter>,
    #[serde(default)]
    pub preamp_db: f64,
    pub limiter: Option<Limiter>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Filter {
    #[serde(rename = "type")]
    pub kind: FilterKind,
    pub freq_hz: f64,
    #[serde(default = "default_q")]
    pub q: f64,
    #[serde(default)]
    pub gain_db: f64,
}

fn default_q() -> f64 {
    std::f64::consts::FRAC_1_SQRT_2
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FilterKind {
    Lowpass,
    Highpass,
    Peaking,
    Lowshelf,
    Highshelf,
    Notch,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Limiter {
    pub threshold_db: f64,
    #[serde(default = "default_release_ms")]
    pub release_ms: u32,
}

fn default_release_ms() -> u32 {
    100
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct RawDisplay {
    pub backend: Backend,
    pub size: Option<String>,
    pub fullscreen: bool,
    pub diagonal_mm: Option<f64>,
    pub scale: Option<f64>,
    pub rotation: u16,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Backend {
    /// `SLINT_BACKEND`, then Slint's own choice.
    #[default]
    Auto,
    Linuxkms,
    Winit,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Backlight {
    pub path: PathBuf,
    #[serde(default = "default_min_percent")]
    pub min_percent: u8,
    /// Off, the config alone sets the levels and the user is offered none.
    #[serde(default = "default_true")]
    pub in_settings: bool,
}

fn default_min_percent() -> u8 {
    5
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LightSensor {
    pub path: PathBuf,
    #[serde(default = "default_channel")]
    pub channel: String,
    #[serde(default = "default_poll_ms")]
    pub poll_ms: u32,
    /// Off, the sensor still tells the night but the user is offered nothing about it.
    #[serde(default = "default_true")]
    pub in_settings: bool,
}

fn default_channel() -> String {
    "in_illuminance".into()
}

fn default_poll_ms() -> u32 {
    1000
}

/// How the voltage of the pack is read as a charge.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BatteryScale {
    Line {
        empty_mv: u32,
        full_mv: u32,
    },
    /// The voltages at 0, 10, … 100 %, strictly rising.
    Curve([u32; 11]),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Battery {
    pub hwmon_name: String,
    pub voltage: String,
    pub current: Option<String>,
    pub current_sign: CurrentSign,
    pub scale: BatteryScale,
    pub poll_s: u32,
    pub low_percent: u8,
    pub low_light_percent: u8,
    /// Off, the indicator still shows but the user is not offered its level.
    pub in_settings: bool,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RawBattery {
    pub hwmon_name: String,
    #[serde(default = "default_voltage")]
    pub voltage: String,
    pub current: Option<String>,
    #[serde(default)]
    pub current_sign: CurrentSign,
    pub empty_mv: Option<u32>,
    pub full_mv: Option<u32>,
    pub curve_mv: Option<Vec<u32>>,
    #[serde(default = "default_poll_s")]
    pub poll_s: u32,
    #[serde(default = "default_low_percent")]
    pub low_percent: u8,
    #[serde(default = "default_low_light_percent")]
    pub low_light_percent: u8,
    #[serde(default = "default_true")]
    pub in_settings: bool,
}

fn default_voltage() -> String {
    "in1_input".into()
}

fn default_poll_s() -> u32 {
    10
}

fn default_low_percent() -> u8 {
    20
}

fn default_low_light_percent() -> u8 {
    50
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CurrentSign {
    #[default]
    ChargePositive,
    DischargePositive,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rtc {
    pub device: PathBuf,
    #[serde(default = "default_true")]
    pub wake: bool,
}

/// Each part is off without its key.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Network {
    pub wpa_socket: Option<PathBuf>,
    pub wired: Option<String>,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct RawInputs {
    pub snooze: Option<RawInput>,
    pub standby: Option<RawInput>,
    pub knob: Option<RawInput>,
    pub knob_button: Option<RawInput>,
}

/// Every key of every source; the checks in `inputs.rs` refuse the keys a source does not use.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RawInput {
    pub source: Source,
    pub device: Option<PathBuf>,
    pub device_name: Option<String>,
    pub code: Option<String>,
    pub axis: Option<String>,
    pub chip: Option<String>,
    pub line: Option<u32>,
    pub line_name: Option<String>,
    pub active_low: Option<bool>,
    pub debounce_ms: Option<u32>,
    pub line_a: Option<LineSpec>,
    pub line_b: Option<LineSpec>,
    pub steps_per_notch: Option<u32>,
    pub reversed: Option<bool>,
    pub key: Option<String>,
    pub keys: Option<Vec<String>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Source {
    Evdev,
    Gpio,
    Keyboard,
}

/// A knob line: an offset on the chip or a line name.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(untagged)]
pub(crate) enum LineSpec {
    Offset(u32),
    Name(String),
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RawPaths {
    pub data_dir: Option<PathBuf>,
    pub cache_dir: Option<PathBuf>,
    #[serde(default = "default_cover_cache_mb")]
    pub cover_cache_mb: u32,
    pub data_unavailable: Option<PathBuf>,
    pub data_repaired: Option<PathBuf>,
}

impl Default for RawPaths {
    fn default() -> Self {
        Self {
            data_dir: None,
            cache_dir: None,
            cover_cache_mb: default_cover_cache_mb(),
            data_unavailable: None,
            data_repaired: None,
        }
    }
}

fn default_cover_cache_mb() -> u32 {
    32
}

/// What the settings of the screen start from.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Ui {
    pub waveform: bool,
}

impl Default for Ui {
    fn default() -> Self {
        Self { waveform: true }
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Log {
    pub level: Level,
    pub filter: Option<String>,
    pub format: LogFormat,
    pub metrics: bool,
    pub metrics_interval_s: u32,
}

impl Default for Log {
    fn default() -> Self {
        Self {
            level: Level::Info,
            filter: None,
            format: LogFormat::Text,
            metrics: false,
            metrics_interval_s: 10,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    Error,
    Warn,
    Info,
    Debug,
    Trace,
}

impl Level {
    pub fn as_str(self) -> &'static str {
        match self {
            Level::Error => "error",
            Level::Warn => "warn",
            Level::Info => "info",
            Level::Debug => "debug",
            Level::Trace => "trace",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LogFormat {
    Text,
    Json,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct System {
    pub healthy_command: Option<Vec<String>>,
    pub clock_command: Option<Vec<String>>,
    pub watchdog_s: u32,
    pub version_file: Option<PathBuf>,
}

impl Default for System {
    fn default() -> Self {
        Self {
            healthy_command: None,
            clock_command: None,
            watchdog_s: 10,
            version_file: None,
        }
    }
}
