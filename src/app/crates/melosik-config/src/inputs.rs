use std::path::PathBuf;

use crate::error::ConfigError;
use crate::schema::{LineSpec, RawInput, RawInputs, Source};

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Inputs {
    pub snooze: Option<ButtonInput>,
    pub standby: Option<ButtonInput>,
    pub knob: Option<KnobInput>,
    pub knob_button: Option<ButtonInput>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeviceRef {
    Path(PathBuf),
    Name(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LineRef {
    Offset(u32),
    Name(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ButtonInput {
    Evdev {
        device: DeviceRef,
        code: String,
    },
    Gpio {
        chip: Option<String>,
        line: LineRef,
        active_low: bool,
        debounce_ms: u32,
    },
    Keyboard {
        key: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KnobInput {
    Evdev {
        device: DeviceRef,
        axis: String,
        steps_per_notch: u32,
        reversed: bool,
    },
    Gpio {
        chip: Option<String>,
        line_a: LineRef,
        line_b: LineRef,
        active_low: bool,
        steps_per_notch: u32,
    },
    Keyboard {
        up: String,
        down: String,
    },
}

impl ButtonInput {
    pub fn is_keyboard(&self) -> bool {
        matches!(self, ButtonInput::Keyboard { .. })
    }
}

impl KnobInput {
    pub fn is_keyboard(&self) -> bool {
        matches!(self, KnobInput::Keyboard { .. })
    }
}

struct Ctx<'a> {
    file: &'a Option<PathBuf>,
    prefix: String,
}

impl Ctx<'_> {
    fn err(&self, key: &str, problem: impl Into<String>) -> ConfigError {
        ConfigError::key(
            self.file.clone(),
            &format!("{}.{key}", self.prefix),
            problem,
        )
    }

    fn required<T>(&self, key: &str, value: Option<T>, source: &str) -> Result<T, ConfigError> {
        value.ok_or_else(|| self.err(key, format!("required with source \"{source}\"")))
    }
}

pub(crate) fn resolve(raw: RawInputs, file: &Option<PathBuf>) -> Result<Inputs, ConfigError> {
    let ctx = |name: &str| Ctx {
        file,
        prefix: format!("inputs.{name}"),
    };
    Ok(Inputs {
        snooze: raw.snooze.map(|r| button(r, &ctx("snooze"))).transpose()?,
        standby: raw
            .standby
            .map(|r| button(r, &ctx("standby")))
            .transpose()?,
        knob: raw.knob.map(|r| knob(r, &ctx("knob"))).transpose()?,
        knob_button: raw
            .knob_button
            .map(|r| button(r, &ctx("knob_button")))
            .transpose()?,
    })
}

fn set_keys(r: &RawInput) -> [(&'static str, bool); 15] {
    [
        ("device", r.device.is_some()),
        ("device_name", r.device_name.is_some()),
        ("code", r.code.is_some()),
        ("axis", r.axis.is_some()),
        ("chip", r.chip.is_some()),
        ("line", r.line.is_some()),
        ("line_name", r.line_name.is_some()),
        ("active_low", r.active_low.is_some()),
        ("debounce_ms", r.debounce_ms.is_some()),
        ("line_a", r.line_a.is_some()),
        ("line_b", r.line_b.is_some()),
        ("steps_per_notch", r.steps_per_notch.is_some()),
        ("reversed", r.reversed.is_some()),
        ("key", r.key.is_some()),
        ("keys", r.keys.is_some()),
    ]
}

/// A key of another source is refused: it would be silently ignored otherwise.
fn only(r: &RawInput, ctx: &Ctx, source: &str, allowed: &[&str]) -> Result<(), ConfigError> {
    match set_keys(r)
        .into_iter()
        .find(|(k, set)| *set && !allowed.contains(k))
    {
        Some((key, _)) => Err(ctx.err(key, format!("not used by source \"{source}\" here"))),
        None => Ok(()),
    }
}

fn device(r: &mut RawInput, ctx: &Ctx) -> Result<DeviceRef, ConfigError> {
    match (r.device.take(), r.device_name.take()) {
        (Some(_), Some(_)) => Err(ctx.err("device", "give device or device_name, not both")),
        (Some(path), None) if path.is_absolute() => Ok(DeviceRef::Path(path)),
        (Some(_), None) => Err(ctx.err("device", "must be an absolute path")),
        (None, Some(name)) => Ok(DeviceRef::Name(name)),
        (None, None) => Err(ctx.err("device", "required with source \"evdev\" (or device_name)")),
    }
}

fn prefixed(ctx: &Ctx, key: &str, value: String, prefixes: &[&str]) -> Result<String, ConfigError> {
    if prefixes.iter().any(|p| value.starts_with(p)) {
        Ok(value)
    } else {
        Err(ctx.err(
            key,
            format!("\"{value}\" must start with {}", prefixes.join(" or ")),
        ))
    }
}

fn button(mut r: RawInput, ctx: &Ctx) -> Result<ButtonInput, ConfigError> {
    match r.source {
        Source::Evdev => {
            only(&r, ctx, "evdev", &["device", "device_name", "code"])?;
            let device = device(&mut r, ctx)?;
            let code = ctx.required("code", r.code, "evdev")?;
            Ok(ButtonInput::Evdev {
                device,
                code: prefixed(ctx, "code", code, &["KEY_", "BTN_"])?,
            })
        }
        Source::Gpio => {
            only(
                &r,
                ctx,
                "gpio",
                &["chip", "line", "line_name", "active_low", "debounce_ms"],
            )?;
            let line = match (r.line, r.line_name) {
                (Some(_), Some(_)) => {
                    return Err(ctx.err("line", "give line or line_name, not both"));
                }
                (Some(offset), None) => LineRef::Offset(offset),
                (None, Some(name)) => LineRef::Name(name),
                (None, None) => {
                    return Err(ctx.err("line", "required with source \"gpio\" (or line_name)"));
                }
            };
            let chip = gpio_chip(r.chip, &[&line], ctx)?;
            Ok(ButtonInput::Gpio {
                chip,
                line,
                active_low: r.active_low.unwrap_or(false),
                debounce_ms: r.debounce_ms.unwrap_or(20),
            })
        }
        Source::Keyboard => {
            only(&r, ctx, "keyboard", &["key"])?;
            Ok(ButtonInput::Keyboard {
                key: ctx.required("key", r.key, "keyboard")?,
            })
        }
    }
}

/// A line offset means nothing without its chip; a line name is searched on every chip.
fn gpio_chip(
    chip: Option<String>,
    lines: &[&LineRef],
    ctx: &Ctx,
) -> Result<Option<String>, ConfigError> {
    if chip.is_none() && lines.iter().any(|l| matches!(l, LineRef::Offset(_))) {
        return Err(ctx.err("chip", "required when a line is given by its offset"));
    }
    Ok(chip)
}

fn line_spec(spec: LineSpec) -> LineRef {
    match spec {
        LineSpec::Offset(o) => LineRef::Offset(o),
        LineSpec::Name(n) => LineRef::Name(n),
    }
}

fn steps_per_notch(set: Option<u32>, default: u32, ctx: &Ctx) -> Result<u32, ConfigError> {
    match set.unwrap_or(default) {
        0 => Err(ctx.err("steps_per_notch", "must be at least 1")),
        n => Ok(n),
    }
}

fn knob(mut r: RawInput, ctx: &Ctx) -> Result<KnobInput, ConfigError> {
    match r.source {
        Source::Evdev => {
            only(
                &r,
                ctx,
                "evdev",
                &[
                    "device",
                    "device_name",
                    "axis",
                    "steps_per_notch",
                    "reversed",
                ],
            )?;
            let device = device(&mut r, ctx)?;
            let axis = ctx.required("axis", r.axis, "evdev")?;
            Ok(KnobInput::Evdev {
                device,
                axis: prefixed(ctx, "axis", axis, &["REL_"])?,
                steps_per_notch: steps_per_notch(r.steps_per_notch, 1, ctx)?,
                reversed: r.reversed.unwrap_or(false),
            })
        }
        Source::Gpio => {
            only(
                &r,
                ctx,
                "gpio",
                &["chip", "line_a", "line_b", "active_low", "steps_per_notch"],
            )?;
            let line_a = line_spec(ctx.required("line_a", r.line_a, "gpio")?);
            let line_b = line_spec(ctx.required("line_b", r.line_b, "gpio")?);
            let chip = gpio_chip(r.chip, &[&line_a, &line_b], ctx)?;
            let steps_per_notch = steps_per_notch(r.steps_per_notch, 4, ctx)?;
            Ok(KnobInput::Gpio {
                chip,
                line_a,
                line_b,
                active_low: r.active_low.unwrap_or(false),
                steps_per_notch,
            })
        }
        Source::Keyboard => {
            only(&r, ctx, "keyboard", &["keys"])?;
            match ctx.required("keys", r.keys, "keyboard")?.as_slice() {
                [up, down] => Ok(KnobInput::Keyboard {
                    up: up.clone(),
                    down: down.clone(),
                }),
                _ => Err(ctx.err("keys", "expected two keys: [up, down]")),
            }
        }
    }
}
