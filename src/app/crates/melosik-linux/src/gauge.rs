use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use melosik_core::{BatteryReading, PowerSource};
use melosik_hal::Gauge;

use crate::sysfs::read_number;

/// Past this discharge current the pack is taken as running on battery. The offset of the gauge
/// alone reads up to about 20 mA either way while mains keeps the pack full, so the bound stays
/// well clear of it, as far from zero as the one above which the pack counts as charging.
const DISCHARGE_THRESHOLD_MA: i32 = -50;

/// How the voltage of the pack is read as a charge.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scale {
    Line {
        empty_mv: u32,
        full_mv: u32,
    },
    /// The voltages at 0, 10, … 100 %, which must rise strictly.
    Curve([u32; 11]),
}

impl Scale {
    pub fn percent(&self, voltage_mv: u32) -> u8 {
        match self {
            Self::Line { empty_mv, full_mv } => percent(voltage_mv, *empty_mv, *full_mv),
            Self::Curve(steps) => curve_percent(voltage_mv, steps),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct GaugeSettings {
    /// Content of the hwmon `name` file: `hwmonN` numbers change between boots.
    pub name: String,
    pub voltage: String,
    pub current: Option<String>,
    pub discharge_positive: bool,
    pub scale: Scale,
}

/// A hwmon power monitor (INA219 and alike) on the battery pack.
#[derive(Debug)]
pub struct HwmonGauge {
    voltage: PathBuf,
    current: Option<PathBuf>,
    settings: GaugeSettings,
}

impl HwmonGauge {
    /// Looks for the device under `class_root`, normally `/sys/class/hwmon`. `NotFound` says that
    /// the device is absent, never that one of its files is: that one is a fault.
    pub fn open(class_root: &Path, settings: GaugeSettings) -> io::Result<Self> {
        let dir = find(class_root, &settings.name)?;
        let voltage = attribute(&dir, &settings.voltage)?;
        let current = match &settings.current {
            Some(file) => Some(attribute(&dir, file)?),
            None => None,
        };
        Ok(Self {
            voltage,
            current,
            settings,
        })
    }
}

fn find(class_root: &Path, name: &str) -> io::Result<PathBuf> {
    for entry in fs::read_dir(class_root)? {
        let dir = entry?.path();
        if fs::read_to_string(dir.join("name")).is_ok_and(|n| n.trim() == name) {
            return Ok(dir);
        }
    }
    Err(io::Error::new(
        io::ErrorKind::NotFound,
        format!("no hwmon device named {name:?} in {}", class_root.display()),
    ))
}

fn attribute(dir: &Path, file: &str) -> io::Result<PathBuf> {
    let path = dir.join(file);
    match fs::metadata(&path) {
        Ok(_) => Ok(path),
        Err(e) => Err(io::Error::other(format!("{}: {e}", path.display()))),
    }
}

/// Linear between the empty and full voltages: coarse, but enough for an indicator.
fn percent(voltage_mv: u32, empty_mv: u32, full_mv: u32) -> u8 {
    let span = full_mv.saturating_sub(empty_mv).max(1);
    let above = voltage_mv.saturating_sub(empty_mv).min(span);
    // above <= span, so the quotient is at most 100.
    u8::try_from(u64::from(above) * 100 / u64::from(span)).unwrap_or(100)
}

/// Linear between two steps of the curve, rounded down as [`percent`] is.
fn curve_percent(voltage_mv: u32, steps: &[u32; 11]) -> u8 {
    let mut tens = 0;
    for pair in steps.windows(2) {
        if voltage_mv < pair[1] {
            let above = voltage_mv.saturating_sub(pair[0]);
            let span = pair[1].saturating_sub(pair[0]).max(1);
            // above < span, so this adds at most 9.
            let units = u64::from(above) * 10 / u64::from(span);
            return tens + u8::try_from(units).unwrap_or(9);
        }
        tens += 10;
    }
    100
}

impl Gauge for HwmonGauge {
    fn read(&mut self) -> io::Result<BatteryReading> {
        let voltage_mv: u32 = read_number(&self.voltage)?;
        let current_ma = match &self.current {
            Some(path) => {
                let raw: i32 = read_number(path)?;
                Some(if self.settings.discharge_positive {
                    raw.saturating_neg()
                } else {
                    raw
                })
            }
            None => None,
        };
        let source = match current_ma {
            Some(ma) if ma < DISCHARGE_THRESHOLD_MA => PowerSource::Battery,
            Some(_) => PowerSource::Mains,
            None => PowerSource::Unknown,
        };
        Ok(BatteryReading {
            voltage_mv,
            current_ma,
            source,
            percent: self.settings.scale.percent(voltage_mv),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings(current: Option<&str>, discharge_positive: bool) -> GaugeSettings {
        GaugeSettings {
            name: "ina219".into(),
            voltage: "in1_input".into(),
            current: current.map(Into::into),
            discharge_positive,
            scale: Scale::Line {
                empty_mv: 9000,
                full_mv: 12600,
            },
        }
    }

    /// A class directory with an unrelated device first, as on a real board.
    fn class(voltage: &str, current: &str) -> tempfile::TempDir {
        let root = tempfile::tempdir().unwrap();
        let other = root.path().join("hwmon0");
        fs::create_dir(&other).unwrap();
        fs::write(other.join("name"), "cpu_thermal\n").unwrap();
        fs::create_dir(root.path().join("hwmon1")).unwrap();
        let dev = root.path().join("hwmon2");
        fs::create_dir(&dev).unwrap();
        fs::write(dev.join("name"), "ina219\n").unwrap();
        fs::write(dev.join("in1_input"), voltage).unwrap();
        fs::write(dev.join("curr1_input"), current).unwrap();
        root
    }

    #[test]
    fn readings_follow_the_files() {
        let root = class("10800\n", "-250\n");
        let mut g = HwmonGauge::open(root.path(), settings(Some("curr1_input"), false)).unwrap();
        assert_eq!(
            g.read().unwrap(),
            BatteryReading {
                voltage_mv: 10800,
                current_ma: Some(-250),
                source: PowerSource::Battery,
                percent: 50
            }
        );
        fs::write(root.path().join("hwmon2/curr1_input"), "-50").unwrap();
        assert_eq!(g.read().unwrap().source, PowerSource::Mains);
        fs::write(root.path().join("hwmon2/curr1_input"), "-51").unwrap();
        assert_eq!(g.read().unwrap().source, PowerSource::Battery);
    }

    #[test]
    fn the_current_sign_is_configurable() {
        let root = class("12600", "250");
        let mut g = HwmonGauge::open(root.path(), settings(Some("curr1_input"), true)).unwrap();
        let r = g.read().unwrap();
        assert_eq!(
            (r.current_ma, r.source, r.percent),
            (Some(-250), PowerSource::Battery, 100)
        );
        let mut g = HwmonGauge::open(root.path(), settings(None, false)).unwrap();
        assert_eq!(g.read().unwrap().source, PowerSource::Unknown);
        assert_eq!(g.read().unwrap().current_ma, None);
    }

    #[test]
    fn percent_is_linear_and_clamped() {
        assert_eq!(percent(8000, 9000, 12600), 0);
        assert_eq!(percent(9000, 9000, 12600), 0);
        assert_eq!(percent(9036, 9000, 12600), 1);
        assert_eq!(percent(12599, 9000, 12600), 99);
        assert_eq!(percent(13000, 9000, 12600), 100);
        assert_eq!(percent(5, 10, 10), 0);
        assert_eq!(percent(11, 10, 10), 100);
    }

    /// Uneven on purpose: a straight line over it would miss every step but the ends.
    const CURVE: [u32; 11] = [
        9000, 10000, 10300, 10500, 10700, 11000, 11300, 11600, 11800, 12000, 12200,
    ];

    #[test]
    fn the_curve_gives_ten_percent_a_step_and_straight_lines_between() {
        let scale = Scale::Curve(CURVE);
        for (step, mv) in CURVE.into_iter().enumerate() {
            assert_eq!(usize::from(scale.percent(mv)), step * 10, "{mv}");
        }
        for (mv, percent) in [
            (9500, 5),
            (9099, 0),
            (9100, 1),
            (9999, 9),
            (10150, 15),
            (10600, 35),
            (12100, 95),
            (12199, 99),
        ] {
            assert_eq!(scale.percent(mv), percent, "{mv}");
        }
    }

    #[test]
    fn the_curve_is_clamped_at_both_ends() {
        let scale = Scale::Curve(CURVE);
        for mv in [0, 8000, 8999] {
            assert_eq!(scale.percent(mv), 0, "{mv}");
        }
        for mv in [12201, 12600, u32::MAX] {
            assert_eq!(scale.percent(mv), 100, "{mv}");
        }
    }

    #[test]
    fn a_reading_follows_the_curve_of_its_settings() {
        let root = class("10150", "-250");
        let on_curve = GaugeSettings {
            scale: Scale::Curve(CURVE),
            ..settings(Some("curr1_input"), false)
        };
        let mut g = HwmonGauge::open(root.path(), on_curve).unwrap();
        assert_eq!(g.read().unwrap().percent, 15);
    }

    #[test]
    fn missing_devices_and_bad_values_are_errors() {
        let root = class("x", "1");
        let e = HwmonGauge::open(
            root.path(),
            GaugeSettings {
                name: "bq27".into(),
                ..settings(None, false)
            },
        )
        .unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::NotFound);
        assert!(e.to_string().contains("\"bq27\""), "{e}");
        let missing_root =
            HwmonGauge::open(&root.path().join("none"), settings(None, false)).unwrap_err();
        assert_eq!(missing_root.kind(), io::ErrorKind::NotFound);
        let wrong_file =
            HwmonGauge::open(root.path(), settings(Some("curr9_input"), false)).unwrap_err();
        assert_eq!(wrong_file.kind(), io::ErrorKind::Other);
        assert!(
            wrong_file.to_string().contains("curr9_input"),
            "{wrong_file}"
        );
        let no_voltage = HwmonGauge::open(
            root.path(),
            GaugeSettings {
                voltage: "in9_input".into(),
                ..settings(None, false)
            },
        )
        .unwrap_err();
        assert_eq!(no_voltage.kind(), io::ErrorKind::Other);
        assert!(no_voltage.to_string().contains("in9_input"), "{no_voltage}");
        let mut g = HwmonGauge::open(root.path(), settings(Some("curr1_input"), false)).unwrap();
        assert_eq!(g.read().unwrap_err().kind(), io::ErrorKind::InvalidData);
        fs::write(root.path().join("hwmon2/in1_input"), "10000").unwrap();
        fs::write(root.path().join("hwmon2/curr1_input"), "").unwrap();
        assert_eq!(g.read().unwrap_err().kind(), io::ErrorKind::InvalidData);
    }
}
