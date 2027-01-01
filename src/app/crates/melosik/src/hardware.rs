//! Opens the adapters the config describes. A function whose section is absent or whose device
//! cannot be opened is left off with one log line: the app starts with whatever is there.

use std::io;
use std::path::PathBuf;
use std::time::Duration;

use melosik_config::{
    BatteryScale, ButtonInput, Config, CurrentSign, DeviceRef, KnobInput, LineRef,
};
use melosik_core::ButtonId;
use melosik_hal::{Backlight, InputSource, LightSensor, NotchCounter, Rtc};
use melosik_linux::backlight::SysfsBacklight;
use melosik_linux::evdev::{Binding, Device, EvdevInput};
use melosik_linux::gauge::{GaugeSettings, HwmonGauge, Scale};
use melosik_linux::gpio::{self, GpioButton, GpioKnob, Line};
use melosik_linux::keyboard::{self, KeyMap, KeyboardSink};
use melosik_linux::light::IioLight;
use melosik_linux::rtc::RtcDevice;

use crate::battery::{Battery, Reopened};
use crate::keys;
use crate::reopen::Reopening;

/// Window input waiting for the io thread; beyond that, input is dropped rather than blocking.
const KEYBOARD_QUEUE: usize = 64;

/// Class directories the hwmon and RTC devices are looked up in.
pub struct Roots {
    pub hwmon: PathBuf,
    pub rtc: PathBuf,
}

impl Default for Roots {
    fn default() -> Self {
        Self {
            hwmon: melosik_linux::HWMON_CLASS.into(),
            rtc: melosik_linux::RTC_CLASS.into(),
        }
    }
}

#[derive(Default)]
pub struct Hardware {
    pub inputs: Vec<Box<dyn InputSource>>,
    /// Where the window posts its keys, when some control is bound to the keyboard.
    pub keyboard: Option<KeyboardSink>,
    pub backlight: Option<Box<dyn Backlight>>,
    pub light: Option<(Box<dyn LightSensor>, Duration)>,
    pub gauge: Option<Battery>,
    pub rtc: Option<Box<dyn Rtc>>,
    /// The functions left off and why, as logged.
    pub disabled: Vec<String>,
}

impl Hardware {
    fn absent(&mut self, function: &str) {
        tracing::info!("{function}: disabled, not configured");
        self.disabled.push(format!("{function}: not configured"));
    }

    /// `setting` quotes the config keys that point at the device, so the log says what to fix.
    fn failed(&mut self, function: &str, setting: &str, error: impl std::fmt::Display) {
        tracing::warn!("{function}: disabled ({setting}): {error}");
        self.disabled
            .push(format!("{function}: {setting}: {error}"));
    }

    /// Takes an absent light sensor out of the config: the rules of the night and the settings
    /// read it, and would offer to follow a sensor that is not there.
    pub fn leave_out_absent(&self, config: &mut Config) {
        if self.light.is_none() {
            config.light_sensor = None;
        }
    }

    fn keep<T>(&mut self, function: &str, setting: &str, opened: io::Result<T>) -> Option<T> {
        opened.map_err(|e| self.failed(function, setting, e)).ok()
    }

    fn input(
        &mut self,
        function: &str,
        setting: &str,
        opened: Opened,
        again: impl FnMut() -> Opened + Send + 'static,
    ) {
        match opened {
            Ok(None) => {}
            Ok(Some(source)) => self.inputs.push(reopening(function, Some(source), again)),
            // A wrong setting stays wrong; a device missing at boot may be plugged in later.
            Err(e) if e.kind() == io::ErrorKind::InvalidInput => self.failed(function, setting, e),
            Err(e) => {
                tracing::warn!("{function}: missing ({setting}): {e}; retrying");
                self.inputs.push(reopening(function, None, again));
            }
        }
    }
}

/// Opens every configured device; needs a tokio runtime with IO for evdev and GPIO.
pub fn open(config: &Config, roots: &Roots) -> Hardware {
    let mut hw = Hardware::default();
    let mut keymap = KeyMap::default();
    let inputs = &config.inputs;
    let buttons = [
        ("inputs.snooze", &inputs.snooze, ButtonId::Snooze),
        ("inputs.standby", &inputs.standby, ButtonId::Standby),
        (
            "inputs.knob_button",
            &inputs.knob_button,
            ButtonId::KnobButton,
        ),
    ];
    for (function, input, id) in buttons {
        match input {
            None => hw.absent(function),
            Some(input) => {
                let setting = button_setting(function, input);
                let opened = open_button(input, id, &mut keymap);
                let input = input.clone();
                let again = move || open_button(&input, id, &mut KeyMap::default());
                hw.input(function, &setting, opened, again);
            }
        }
    }
    match &inputs.knob {
        None => hw.absent("inputs.knob"),
        Some(input) => {
            let setting = knob_setting("inputs.knob", input);
            let opened = open_knob(input, &mut keymap);
            let input = input.clone();
            let again = move || open_knob(&input, &mut KeyMap::default());
            hw.input("inputs.knob", &setting, opened, again);
        }
    }
    if !keymap.is_empty() {
        let (sink, input) = keyboard::keyboard(keymap, KEYBOARD_QUEUE);
        hw.inputs.push(Box::new(input));
        hw.keyboard = Some(sink);
    }

    match &config.backlight {
        None => hw.absent("backlight"),
        Some(b) => {
            let opened = SysfsBacklight::open(&b.path);
            hw.backlight = hw
                .keep(
                    "backlight",
                    &format!("backlight.path = {:?}", b.path),
                    opened,
                )
                .map(|b| {
                    tracing::info!("backlight: max_brightness {}", b.max());
                    Box::new(b) as Box<dyn Backlight>
                });
        }
    }
    match &config.light_sensor {
        None => hw.absent("light_sensor"),
        Some(l) => {
            let opened = IioLight::open(&l.path, &l.channel);
            let period = Duration::from_millis(l.poll_ms.into());
            hw.light = hw
                .keep(
                    "light_sensor",
                    &format!("light_sensor.path = {:?}", l.path),
                    opened,
                )
                .map(|s| (Box::new(s) as Box<dyn LightSensor>, period));
        }
    }
    match &config.battery {
        None => hw.absent("battery"),
        Some(b) => {
            let settings = GaugeSettings {
                name: b.hwmon_name.clone(),
                voltage: b.voltage.clone(),
                current: b.current.clone(),
                discharge_positive: b.current_sign == CurrentSign::DischargePositive,
                scale: match b.scale {
                    BatteryScale::Line { empty_mv, full_mv } => Scale::Line { empty_mv, full_mv },
                    BatteryScale::Curve(steps) => Scale::Curve(steps),
                },
            };
            let hwmon = roots.hwmon.clone();
            hw.gauge = Some(Battery {
                gauge: Box::new(Reopened::new(move || {
                    HwmonGauge::open(&hwmon, settings.clone())
                })),
                setting: format!("battery.hwmon_name = {:?}", b.hwmon_name),
                period: Duration::from_secs(b.poll_s.into()),
                low_percent: b.low_percent,
            });
        }
    }
    match &config.rtc {
        None => hw.absent("rtc"),
        Some(r) => {
            let opened = RtcDevice::open(&roots.rtc, &r.device);
            let setting = format!("rtc.device = {:?}", r.device);
            hw.rtc = hw
                .keep("rtc", &setting, opened)
                .map(|r| Box::new(r) as Box<dyn Rtc>);
        }
    }
    hw
}

fn device(d: &DeviceRef) -> Device {
    match d {
        DeviceRef::Path(p) => Device::Path(p.clone()),
        DeviceRef::Name(n) => Device::Name(n.clone()),
    }
}

fn line(l: &LineRef) -> Line {
    match l {
        LineRef::Offset(o) => Line::Offset(*o),
        LineRef::Name(n) => Line::Name(n.clone()),
    }
}

fn device_setting(f: &str, d: &DeviceRef) -> String {
    match d {
        DeviceRef::Path(p) => format!("{f}.device = {p:?}"),
        DeviceRef::Name(n) => format!("{f}.device_name = {n:?}"),
    }
}

fn gpio_setting(f: &str, chip: Option<&str>, lines: &[(&str, &LineRef)]) -> String {
    let mut keys: Vec<String> = chip
        .map(|c| format!("{f}.chip = {c:?}"))
        .into_iter()
        .collect();
    for (key, l) in lines {
        keys.push(match l {
            LineRef::Offset(o) => format!("{f}.{key} = {o}"),
            LineRef::Name(n) => format!("{f}.{key} = {n:?}"),
        });
    }
    keys.join(", ")
}

fn button_setting(f: &str, input: &ButtonInput) -> String {
    match input {
        ButtonInput::Keyboard { key } => format!("{f}.key = {key:?}"),
        ButtonInput::Evdev { device: d, code } => {
            format!("{}, {f}.code = {code:?}", device_setting(f, d))
        }
        // A button takes a line name under its own key; a knob line takes either.
        ButtonInput::Gpio { chip, line, .. } => {
            let key = match line {
                LineRef::Offset(_) => "line",
                LineRef::Name(_) => "line_name",
            };
            gpio_setting(f, chip.as_deref(), &[(key, line)])
        }
    }
}

fn knob_setting(f: &str, input: &KnobInput) -> String {
    match input {
        KnobInput::Keyboard { up, down } => format!("{f}.keys = [{up:?}, {down:?}]"),
        KnobInput::Evdev {
            device: d, axis, ..
        } => {
            format!("{}, {f}.axis = {axis:?}", device_setting(f, d))
        }
        KnobInput::Gpio {
            chip,
            line_a,
            line_b,
            ..
        } => gpio_setting(
            f,
            chip.as_deref(),
            &[("line_a", line_a), ("line_b", line_b)],
        ),
    }
}

fn key(name: &str) -> io::Result<String> {
    keys::canonical(name)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, format!("unknown key {name:?}")))
}

type Opened = io::Result<Option<Box<dyn InputSource>>>;

/// Only device sources get here: a keyboard binding opens nothing, so it never ends.
fn reopening(
    function: &str,
    source: Option<Box<dyn InputSource>>,
    mut again: impl FnMut() -> Opened + Send + 'static,
) -> Box<dyn InputSource> {
    let open = move || {
        again()?.ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no device to open"))
    };
    Box::new(Reopening::new(function, source, Box::new(open)))
}

/// `None` for a keyboard binding: the window is its source.
fn open_button(input: &ButtonInput, id: ButtonId, keymap: &mut KeyMap) -> Opened {
    match input {
        ButtonInput::Keyboard { key: name } => {
            keymap.bind_button(&key(name)?, id);
            Ok(None)
        }
        ButtonInput::Evdev { device: d, code } => Ok(Some(Box::new(EvdevInput::open(
            &device(d),
            Binding::key(code, id)?,
        )?))),
        ButtonInput::Gpio {
            chip,
            line: l,
            active_low,
            debounce_ms,
        } => {
            let lines = gpio::request(chip.as_deref(), &[line(l)], *active_low)?;
            let pressed = lines.levels.first().copied().unwrap_or_default();
            let debounce = Duration::from_millis((*debounce_ms).into());
            Ok(Some(Box::new(GpioButton::new(
                lines.edges,
                id,
                pressed,
                debounce,
            ))))
        }
    }
}

fn open_knob(input: &KnobInput, keymap: &mut KeyMap) -> Opened {
    match input {
        KnobInput::Keyboard { up, down } => {
            keymap.bind_knob(&key(up)?, &key(down)?);
            Ok(None)
        }
        KnobInput::Evdev {
            device: d,
            axis,
            steps_per_notch,
            reversed,
        } => Ok(Some(Box::new(EvdevInput::open(
            &device(d),
            Binding::axis(axis, NotchCounter::new(*steps_per_notch, *reversed))?,
        )?))),
        KnobInput::Gpio {
            chip,
            line_a,
            line_b,
            active_low,
            steps_per_notch,
        } => {
            let lines = gpio::request(chip.as_deref(), &[line(line_a), line(line_b)], *active_low)?;
            let (Some(&a_offset), &[a, b]) = (lines.offsets.first(), lines.levels.as_slice())
            else {
                return Err(io::Error::other("the chip did not return two lines"));
            };
            Ok(Some(Box::new(GpioKnob::new(
                lines.edges,
                a_offset,
                (a, b),
                *steps_per_notch,
            ))))
        }
    }
}
