use std::io;
use std::path::PathBuf;
use std::str::FromStr;

use evdev::{EventSummary, KeyCode, RelativeAxisCode};
use futures_util::stream;
use melosik_core::{ButtonId, HalEvent};
use melosik_hal::{EventStream, InputSource};

#[derive(Clone, Debug, PartialEq)]
pub enum Device {
    Path(PathBuf),
    /// The name the driver reports: event numbers change with the probe order.
    Name(String),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Binding {
    Key { code: KeyCode, id: ButtonId },
    Axis(RelativeAxisCode),
}

impl Binding {
    pub fn key(name: &str, id: ButtonId) -> io::Result<Self> {
        let code = KeyCode::from_str(name).map_err(|_| unknown("key code", name))?;
        Ok(Self::Key { code, id })
    }

    pub fn axis(name: &str) -> io::Result<Self> {
        RelativeAxisCode::from_str(name)
            .map(Self::Axis)
            .map_err(|_| unknown("axis", name))
    }

    /// Autorepeat (value 2) is dropped: the app times long presses itself.
    pub fn translate(&self, event: EventSummary) -> Option<HalEvent> {
        match (*self, event) {
            (Self::Key { code, id }, EventSummary::Key(_, got, value))
                if got == code && value != 2 =>
            {
                Some(HalEvent::Button {
                    id,
                    pressed: value == 1,
                })
            }
            (Self::Axis(axis), EventSummary::RelativeAxis(_, got, delta))
                if got == axis && delta != 0 =>
            {
                Some(HalEvent::Knob { delta })
            }
            _ => None,
        }
    }
}

fn unknown(what: &str, name: &str) -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidInput,
        format!("unknown {what} {name:?}"),
    )
}

pub struct EvdevInput {
    device: evdev::Device,
    binding: Binding,
}

impl EvdevInput {
    /// Fails with `NotFound` when the device is missing, and with `InvalidInput`, which is not
    /// worth retrying, when it does not report the bound code.
    pub fn open(device: &Device, binding: Binding) -> io::Result<Self> {
        let device = match device {
            Device::Path(path) => evdev::Device::open(path)?,
            Device::Name(name) => evdev::enumerate()
                .map(|(_, d)| d)
                .find(|d| d.name() == Some(name.as_str()))
                .ok_or_else(|| {
                    io::Error::new(
                        io::ErrorKind::NotFound,
                        format!("no input device named {name:?}"),
                    )
                })?,
        };
        let reported = match binding {
            Binding::Key { code, .. } => device.supported_keys().is_some_and(|k| k.contains(code)),
            Binding::Axis(axis) => device
                .supported_relative_axes()
                .is_some_and(|a| a.contains(axis)),
        };
        if !reported {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!(
                    "{:?} does not report {binding:?}",
                    device.name().unwrap_or_default()
                ),
            ));
        }
        Ok(Self { device, binding })
    }
}

impl InputSource for EvdevInput {
    fn events(self: Box<Self>) -> EventStream {
        let binding = self.binding;
        let events = match self.device.into_event_stream() {
            Ok(events) => events,
            Err(e) => return Box::pin(stream::iter([Err(e)])),
        };
        Box::pin(stream::unfold(Some(events), move |state| async move {
            let mut events = state?;
            loop {
                match events.next_event().await {
                    Ok(event) => {
                        if let Some(hal) = binding.translate(event.destructure()) {
                            return Some((Ok(hal), Some(events)));
                        }
                    }
                    Err(e) => return Some((Err(e), None)),
                }
            }
        }))
    }
}

#[cfg(test)]
mod tests {
    use evdev::{EventType, InputEvent};

    use super::*;

    fn key(code: KeyCode, value: i32) -> EventSummary {
        InputEvent::new(EventType::KEY.0, code.0, value).destructure()
    }

    fn rel(axis: RelativeAxisCode, value: i32) -> EventSummary {
        InputEvent::new(EventType::RELATIVE.0, axis.0, value).destructure()
    }

    #[test]
    fn keys_give_press_and_release_without_autorepeat() {
        let b = Binding::key("KEY_POWER", ButtonId::Standby).unwrap();
        let ev = |pressed| {
            Some(HalEvent::Button {
                id: ButtonId::Standby,
                pressed,
            })
        };
        assert_eq!(b.translate(key(KeyCode::KEY_POWER, 1)), ev(true));
        assert_eq!(b.translate(key(KeyCode::KEY_POWER, 2)), None);
        assert_eq!(b.translate(key(KeyCode::KEY_POWER, 0)), ev(false));
        assert_eq!(b.translate(key(KeyCode::KEY_A, 1)), None);
        assert_eq!(b.translate(rel(RelativeAxisCode::REL_X, 1)), None);
    }

    #[test]
    fn the_axis_gives_signed_steps() {
        let b = Binding::axis("REL_X").unwrap();
        assert_eq!(
            b.translate(rel(RelativeAxisCode::REL_X, -2)),
            Some(HalEvent::Knob { delta: -2 })
        );
        assert_eq!(
            b.translate(rel(RelativeAxisCode::REL_X, 1)),
            Some(HalEvent::Knob { delta: 1 })
        );
        assert_eq!(b.translate(rel(RelativeAxisCode::REL_X, 0)), None);
        assert_eq!(b.translate(rel(RelativeAxisCode::REL_WHEEL, 1)), None);
        assert_eq!(b.translate(key(KeyCode::KEY_A, 1)), None);
    }

    #[test]
    fn unknown_names_are_refused() {
        assert_eq!(
            Binding::key("KEY_NOPE", ButtonId::Snooze)
                .unwrap_err()
                .kind(),
            io::ErrorKind::InvalidInput
        );
        assert_eq!(
            Binding::axis("REL_NOPE").unwrap_err().to_string(),
            "unknown axis \"REL_NOPE\""
        );
    }

    #[test]
    fn a_missing_device_is_an_error() {
        let b = Binding::axis("REL_X").unwrap();
        let missing = EvdevInput::open(&Device::Path("/nonexistent/event9".into()), b)
            .err()
            .unwrap();
        assert_eq!(missing.kind(), io::ErrorKind::NotFound);
        let named = EvdevInput::open(&Device::Name("melosik-test-none".into()), b)
            .err()
            .unwrap();
        assert_eq!(named.kind(), io::ErrorKind::NotFound);
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("event0");
        std::fs::write(&file, "").unwrap();
        assert!(
            EvdevInput::open(&Device::Path(file), b).is_err(),
            "not an input device"
        );
    }
}
