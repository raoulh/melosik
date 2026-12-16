use std::io;
use std::path::{Path, PathBuf};

use melosik_hal::LightSensor;

use crate::sysfs::read_number;

/// An IIO light channel: `<channel>_input` in lux when the driver provides it, otherwise
/// `(<channel>_raw + <channel>_offset) * <channel>_scale`, all three read each time: a driver
/// changes the scale with its gain or integration time.
#[derive(Debug)]
pub struct IioLight {
    value: PathBuf,
    offset: Option<PathBuf>,
    scale: Option<PathBuf>,
}

impl IioLight {
    pub fn open(dir: &Path, channel: &str) -> io::Result<Self> {
        let input = dir.join(format!("{channel}_input"));
        if input.is_file() {
            return Ok(Self {
                value: input,
                offset: None,
                scale: None,
            });
        }
        let raw = dir.join(format!("{channel}_raw"));
        if !raw.is_file() {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                format!("{}: no {channel}_input or {channel}_raw", dir.display()),
            ));
        }
        let optional = |suffix: &str| {
            let path = dir.join(format!("{channel}_{suffix}"));
            path.is_file().then_some(path)
        };
        let light = Self {
            value: raw,
            offset: optional("offset"),
            scale: optional("scale"),
        };
        read_or(light.offset.as_ref(), 0.0)?;
        read_or(light.scale.as_ref(), 1.0)?;
        Ok(light)
    }
}

fn read_or(path: Option<&PathBuf>, default: f32) -> io::Result<f32> {
    path.map_or(Ok(default), |p| read_number(p))
}

impl LightSensor for IioLight {
    fn read_lux(&mut self) -> io::Result<f32> {
        let value: f32 = read_number(&self.value)?;
        let offset = read_or(self.offset.as_ref(), 0.0)?;
        Ok((value + offset) * read_or(self.scale.as_ref(), 1.0)?)
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn device(files: &[(&str, &str)]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for (name, value) in files {
            fs::write(dir.path().join(name), value).unwrap();
        }
        dir
    }

    #[test]
    fn the_processed_value_is_preferred() {
        let dir = device(&[
            ("in_illuminance_input", "12.5\n"),
            ("in_illuminance_raw", "999"),
        ]);
        assert_eq!(
            IioLight::open(dir.path(), "in_illuminance")
                .unwrap()
                .read_lux()
                .unwrap(),
            12.5
        );
    }

    #[test]
    fn a_raw_value_is_offset_and_scaled() {
        let dir = device(&[
            ("in_illuminance_raw", "100"),
            ("in_illuminance_offset", "-20"),
            ("in_illuminance_scale", "0.5"),
        ]);
        let mut light = IioLight::open(dir.path(), "in_illuminance").unwrap();
        assert_eq!(light.read_lux().unwrap(), 40.0);
        fs::write(dir.path().join("in_illuminance_raw"), "300").unwrap();
        assert_eq!(light.read_lux().unwrap(), 140.0);
        fs::write(dir.path().join("in_illuminance_scale"), "0.25").unwrap();
        fs::write(dir.path().join("in_illuminance_offset"), "0").unwrap();
        assert_eq!(light.read_lux().unwrap(), 75.0);
        let dir = device(&[("in_intensity_raw", "7")]);
        assert_eq!(
            IioLight::open(dir.path(), "in_intensity")
                .unwrap()
                .read_lux()
                .unwrap(),
            7.0
        );
    }

    #[test]
    fn a_missing_channel_or_bad_value_is_an_error() {
        let dir = device(&[("in_intensity_raw", "7")]);
        let e = IioLight::open(dir.path(), "in_illuminance").unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::NotFound);
        let dir = device(&[("in_illuminance_raw", "7"), ("in_illuminance_scale", "?")]);
        assert_eq!(
            IioLight::open(dir.path(), "in_illuminance")
                .unwrap_err()
                .kind(),
            io::ErrorKind::InvalidData
        );
        let dir = device(&[("in_illuminance_input", "busy")]);
        let mut light = IioLight::open(dir.path(), "in_illuminance").unwrap();
        assert_eq!(
            light.read_lux().unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
        fs::remove_file(dir.path().join("in_illuminance_input")).unwrap();
        assert_eq!(
            light.read_lux().unwrap_err().kind(),
            io::ErrorKind::NotFound
        );
    }
}
