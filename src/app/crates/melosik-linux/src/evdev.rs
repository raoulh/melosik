use std::io;
use std::path::PathBuf;
use std::str::FromStr;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use evdev::{EventSummary, KeyCode, RelativeAxisCode};
use futures_util::stream;
use melosik_core::{ButtonId, HalEvent};
use melosik_hal::{EventStream, InputSource, NotchCounter};

#[derive(Clone, Debug, PartialEq)]
pub enum Device {
    Path(PathBuf),
    /// The name the driver reports: event numbers change with the probe order.
    Name(String),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Binding {
    Key { code: KeyCode, id: ButtonId },
    Axis(RelativeAxisCode, NotchCounter),
}

impl Binding {
    pub fn key(name: &str, id: ButtonId) -> io::Result<Self> {
        let code = KeyCode::from_str(name).map_err(|_| unknown("key code", name))?;
        Ok(Self::Key { code, id })
    }

    pub fn axis(name: &str, counter: NotchCounter) -> io::Result<Self> {
        RelativeAxisCode::from_str(name)
            .map(|axis| Self::Axis(axis, counter))
            .map_err(|_| unknown("axis", name))
    }

    /// Autorepeat (value 2) is dropped: the app times long presses itself.
    pub fn translate(&mut self, event: EventSummary) -> Option<HalEvent> {
        match (self, event) {
            (Self::Key { code, id }, EventSummary::Key(_, got, value))
                if got == *code && value != 2 =>
            {
                Some(HalEvent::Button {
                    id: *id,
                    pressed: value == 1,
                })
            }
            (Self::Axis(axis, counter), EventSummary::RelativeAxis(_, got, steps))
                if got == *axis =>
            {
                counter.turn(steps).map(|delta| HalEvent::Knob { delta })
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

/// Inputs lost together look for their device within a few milliseconds of each other, and
/// listing opens every input device: one listing serves them all.
const LISTING_AGE: Duration = Duration::from_millis(100);

static LISTING: Mutex<Listing> = Mutex::new(Listing {
    taken: None,
    devices: Vec::new(),
});

struct Listing {
    taken: Option<Instant>,
    devices: Vec<(PathBuf, String)>,
}

impl Listing {
    fn find(
        &mut self,
        name: &str,
        now: impl Fn() -> Instant,
        list: impl FnOnce() -> Vec<(PathBuf, String)>,
    ) -> Option<PathBuf> {
        // Dated after the listing, which may itself outlast the age.
        if self.taken.is_none_or(|t| now() - t >= LISTING_AGE) {
            self.devices = list();
            self.taken = Some(now());
        }
        self.devices
            .iter()
            .find(|(_, n)| n == name)
            .map(|(path, _)| path.clone())
    }
}

fn not_there(name: &str) -> io::Error {
    io::Error::new(
        io::ErrorKind::NotFound,
        format!("no input device named {name:?}"),
    )
}

/// Event numbers are reused: a listed path may be another device's by the time it is open.
fn check_name(found: Option<&str>, name: &str) -> io::Result<()> {
    if found == Some(name) {
        Ok(())
    } else {
        Err(not_there(name))
    }
}

fn open_named(name: &str) -> io::Result<evdev::Device> {
    let path = LISTING
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .find(name, Instant::now, || {
            evdev::enumerate()
                .filter_map(|(path, d)| Some((path, d.name()?.to_owned())))
                .collect()
        })
        .ok_or_else(|| not_there(name))?;
    let device = evdev::Device::open(path)?;
    check_name(device.name(), name)?;
    Ok(device)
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
            Device::Name(name) => open_named(name)?,
        };
        let (reported, bound) = match binding {
            Binding::Key { code, .. } => (
                device.supported_keys().is_some_and(|k| k.contains(code)),
                format!("{code:?}"),
            ),
            Binding::Axis(axis, _) => (
                device
                    .supported_relative_axes()
                    .is_some_and(|a| a.contains(axis)),
                format!("{axis:?}"),
            ),
        };
        if !reported {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!(
                    "{:?} does not report {bound}",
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
        Box::pin(stream::unfold(
            Some((events, binding)),
            |state| async move {
                let (mut events, mut binding) = state?;
                loop {
                    match events.next_event().await {
                        Ok(event) => {
                            if let Some(hal) = binding.translate(event.destructure()) {
                                return Some((Ok(hal), Some((events, binding))));
                            }
                        }
                        Err(e) => return Some((Err(e), None)),
                    }
                }
            },
        ))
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

    fn axis(name: &str, steps_per_notch: u32, reversed: bool) -> io::Result<Binding> {
        Binding::axis(name, NotchCounter::new(steps_per_notch, reversed))
    }

    #[test]
    fn keys_give_press_and_release_without_autorepeat() {
        let mut b = Binding::key("KEY_POWER", ButtonId::Standby).unwrap();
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
        let mut b = axis("REL_X", 1, false).unwrap();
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
    fn the_axis_counts_steps_into_notches() {
        let mut b = axis("REL_DIAL", 2, true).unwrap();
        let dial = |v| rel(RelativeAxisCode::REL_DIAL, v);
        assert_eq!(b.translate(dial(-1)), None);
        assert_eq!(b.translate(dial(-1)), Some(HalEvent::Knob { delta: 1 }));
        assert_eq!(b.translate(dial(4)), Some(HalEvent::Knob { delta: -2 }));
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
            axis("REL_NOPE", 1, false).unwrap_err().to_string(),
            "unknown axis \"REL_NOPE\""
        );
    }

    #[test]
    fn one_listing_serves_the_lookups_that_come_together() {
        let mut listing = Listing {
            taken: None,
            devices: Vec::new(),
        };
        let start = Instant::now();
        let pad = || vec![(PathBuf::from("event3"), "pad".to_owned())];
        assert_eq!(listing.find("pad", || start, Vec::new), None);
        let soon = start + LISTING_AGE / 2;
        assert_eq!(listing.find("pad", || soon, pad), None);
        let later = start + LISTING_AGE;
        assert_eq!(
            listing.find("pad", || later, pad),
            Some(PathBuf::from("event3"))
        );
        let other = || vec![(PathBuf::from("event4"), "other".to_owned())];
        assert_eq!(listing.find("other", || later, other), None);
    }

    #[test]
    fn a_path_taken_by_another_device_counts_as_missing() {
        assert!(check_name(Some("pad"), "pad").is_ok());
        for found in [Some("other"), None] {
            let e = check_name(found, "pad").unwrap_err();
            assert_eq!(e.kind(), io::ErrorKind::NotFound);
        }
    }

    #[test]
    fn a_missing_device_is_an_error() {
        let b = axis("REL_X", 1, false).unwrap();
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
