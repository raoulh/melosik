use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use melosik_core::{BatteryReading, PowerSource};
use melosik_hal::Gauge;

use crate::sysfs::read_number;

/// Below this discharge current the pack is taken as running on battery; smaller values are
/// sensor noise while mains keeps the pack full.
const DISCHARGE_THRESHOLD_MA: i32 = -10;

#[derive(Clone, Debug, PartialEq)]
pub struct GaugeSettings {
    /// Content of the hwmon `name` file: `hwmonN` numbers change between boots.
    pub name: String,
    pub voltage: String,
    pub current: Option<String>,
    pub discharge_positive: bool,
    pub empty_mv: u32,
    pub full_mv: u32,
}

/// A hwmon power monitor (INA219 and alike) on the battery pack.
#[derive(Debug)]
pub struct HwmonGauge {
    voltage: PathBuf,
    current: Option<PathBuf>,
    settings: GaugeSettings,
}

impl HwmonGauge {
    /// Looks for the device under `class_root`, normally `/sys/class/hwmon`.
    pub fn open(class_root: &Path, settings: GaugeSettings) -> io::Result<Self> {
        let dir = find(class_root, &settings.name)?;
        let voltage = dir.join(&settings.voltage);
        fs::metadata(&voltage)?;
        let current = match &settings.current {
            Some(file) => {
                let path = dir.join(file);
                fs::metadata(&path)?;
                Some(path)
            }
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

/// Linear between the empty and full voltages: coarse, but enough for an indicator.
pub fn percent(voltage_mv: u32, empty_mv: u32, full_mv: u32) -> u8 {
    let span = full_mv.saturating_sub(empty_mv).max(1);
    let above = voltage_mv.saturating_sub(empty_mv).min(span);
    // above <= span, so the quotient is at most 100.
    u8::try_from(u64::from(above) * 100 / u64::from(span)).unwrap_or(100)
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
            percent: percent(voltage_mv, self.settings.empty_mv, self.settings.full_mv),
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
            empty_mv: 9000,
            full_mv: 12600,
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
        fs::write(root.path().join("hwmon2/curr1_input"), "-10").unwrap();
        assert_eq!(g.read().unwrap().source, PowerSource::Mains);
        fs::write(root.path().join("hwmon2/curr1_input"), "-11").unwrap();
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
        assert_eq!(wrong_file.kind(), io::ErrorKind::NotFound);
        let no_voltage = HwmonGauge::open(
            root.path(),
            GaugeSettings {
                voltage: "in9_input".into(),
                ..settings(None, false)
            },
        );
        assert_eq!(no_voltage.unwrap_err().kind(), io::ErrorKind::NotFound);
        let mut g = HwmonGauge::open(root.path(), settings(Some("curr1_input"), false)).unwrap();
        assert_eq!(g.read().unwrap_err().kind(), io::ErrorKind::InvalidData);
        fs::write(root.path().join("hwmon2/in1_input"), "10000").unwrap();
        fs::write(root.path().join("hwmon2/curr1_input"), "").unwrap();
        assert_eq!(g.read().unwrap_err().kind(), io::ErrorKind::InvalidData);
    }
}
