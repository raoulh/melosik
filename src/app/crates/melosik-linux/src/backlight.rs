use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use melosik_hal::Backlight;

use crate::sysfs::read_number;

/// A `/sys/class/backlight/<name>` directory.
#[derive(Debug)]
pub struct SysfsBacklight {
    brightness: PathBuf,
    max: u32,
}

impl SysfsBacklight {
    pub fn open(dir: &Path) -> io::Result<Self> {
        let max = read_number(&dir.join("max_brightness"))?;
        if max == 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "max_brightness is 0",
            ));
        }
        let brightness = dir.join("brightness");
        // Fail at start, not at the first night-mode change, when the file is missing.
        fs::metadata(&brightness)?;
        Ok(Self { brightness, max })
    }
}

impl Backlight for SysfsBacklight {
    fn max(&self) -> u32 {
        self.max
    }

    fn level(&self) -> io::Result<u32> {
        read_number(&self.brightness)
    }

    fn set(&mut self, level: u32) -> io::Result<()> {
        fs::write(&self.brightness, level.min(self.max).to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn device(max: &str) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("max_brightness"), max).unwrap();
        fs::write(dir.path().join("brightness"), "0\n").unwrap();
        dir
    }

    #[test]
    fn levels_are_written_and_clamped() {
        let dir = device("255\n");
        let mut bl = SysfsBacklight::open(dir.path()).unwrap();
        assert_eq!(bl.max(), 255);
        assert_eq!(bl.level().unwrap(), 0);
        bl.set(100).unwrap();
        assert_eq!(bl.level().unwrap(), 100);
        assert_eq!(
            fs::read_to_string(dir.path().join("brightness")).unwrap(),
            "100"
        );
        bl.set(1000).unwrap();
        assert_eq!(
            fs::read_to_string(dir.path().join("brightness")).unwrap(),
            "255"
        );
    }

    #[test]
    fn a_missing_or_unreadable_device_is_refused() {
        let empty = tempfile::tempdir().unwrap();
        assert_eq!(
            SysfsBacklight::open(empty.path()).unwrap_err().kind(),
            io::ErrorKind::NotFound
        );
        for bad in ["0", "bright"] {
            let dir = device(bad);
            assert_eq!(
                SysfsBacklight::open(dir.path()).unwrap_err().kind(),
                io::ErrorKind::InvalidData
            );
        }
        let dir = device("10");
        fs::remove_file(dir.path().join("brightness")).unwrap();
        assert_eq!(
            SysfsBacklight::open(dir.path()).unwrap_err().kind(),
            io::ErrorKind::NotFound
        );
    }
}
