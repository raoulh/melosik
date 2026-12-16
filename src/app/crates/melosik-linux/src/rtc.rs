use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use melosik_hal::Rtc;

use crate::sysfs::read_number;

/// An RTC driven through its sysfs class directory, which needs no ioctl: `since_epoch` gives
/// the time and `wakealarm` takes the wake time in seconds since the epoch.
#[derive(Debug)]
pub struct RtcDevice {
    dir: PathBuf,
}

impl RtcDevice {
    /// `device` is the configured `/dev/rtcN`; its sysfs directory is looked for under
    /// `class_root`, normally `/sys/class/rtc`.
    pub fn open(class_root: &Path, device: &Path) -> io::Result<Self> {
        let name = device.file_name().ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("{}: not a device", device.display()),
            )
        })?;
        let dir = class_root.join(name);
        fs::metadata(dir.join("since_epoch"))?;
        fs::metadata(dir.join("wakealarm"))?;
        Ok(Self { dir })
    }
}

impl Rtc for RtcDevice {
    fn read_time(&mut self) -> io::Result<SystemTime> {
        let secs: u64 = read_number(&self.dir.join("since_epoch"))?;
        Ok(SystemTime::UNIX_EPOCH + Duration::from_secs(secs))
    }

    fn set_wake(&mut self, at: SystemTime) -> io::Result<()> {
        let secs = at
            .duration_since(SystemTime::UNIX_EPOCH)
            .map_err(|_| past(at))?
            .as_secs();
        if SystemTime::UNIX_EPOCH + Duration::from_secs(secs) <= self.read_time()? {
            return Err(past(at));
        }
        // The kernel refuses a new alarm with EBUSY while one is armed.
        self.clear_wake()?;
        fs::write(self.dir.join("wakealarm"), secs.to_string())
    }

    fn clear_wake(&mut self) -> io::Result<()> {
        fs::write(self.dir.join("wakealarm"), "0")
    }
}

fn past(at: SystemTime) -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidInput,
        format!("wake time {at:?} is not after the RTC time"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: u64 = 1_800_000_000;

    fn class() -> tempfile::TempDir {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("rtc0");
        fs::create_dir(&dir).unwrap();
        fs::write(dir.join("since_epoch"), format!("{NOW}\n")).unwrap();
        fs::write(dir.join("wakealarm"), "").unwrap();
        root
    }

    fn wakealarm(root: &tempfile::TempDir) -> String {
        fs::read_to_string(root.path().join("rtc0/wakealarm")).unwrap()
    }

    fn at(secs: u64) -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(secs)
    }

    #[test]
    fn the_wake_alarm_is_programmed_from_the_rtc_time() {
        let root = class();
        let mut rtc = RtcDevice::open(root.path(), Path::new("/dev/rtc0")).unwrap();
        assert_eq!(rtc.read_time().unwrap(), at(NOW));
        rtc.set_wake(at(NOW + 3600) + Duration::from_millis(900))
            .unwrap();
        assert_eq!(wakealarm(&root), (NOW + 3600).to_string());
        rtc.clear_wake().unwrap();
        assert_eq!(wakealarm(&root), "0");
    }

    #[test]
    fn a_wake_time_not_after_the_rtc_time_is_refused() {
        let root = class();
        let mut rtc = RtcDevice::open(root.path(), Path::new("/dev/rtc0")).unwrap();
        for t in [
            at(NOW),
            at(NOW) + Duration::from_millis(500),
            at(NOW - 1),
            SystemTime::UNIX_EPOCH - Duration::from_secs(1),
        ] {
            assert_eq!(
                rtc.set_wake(t).unwrap_err().kind(),
                io::ErrorKind::InvalidInput
            );
        }
        assert_eq!(wakealarm(&root), "", "nothing written");
        rtc.set_wake(at(NOW + 1)).unwrap();
        assert_eq!(wakealarm(&root), (NOW + 1).to_string());
    }

    #[test]
    fn a_missing_device_or_bad_time_is_an_error() {
        let root = class();
        assert_eq!(
            RtcDevice::open(root.path(), Path::new("/dev/rtc1"))
                .unwrap_err()
                .kind(),
            io::ErrorKind::NotFound
        );
        assert_eq!(
            RtcDevice::open(root.path(), Path::new("/"))
                .unwrap_err()
                .kind(),
            io::ErrorKind::InvalidInput
        );
        fs::remove_file(root.path().join("rtc0/wakealarm")).unwrap();
        assert_eq!(
            RtcDevice::open(root.path(), Path::new("/dev/rtc0"))
                .unwrap_err()
                .kind(),
            io::ErrorKind::NotFound
        );
        let root = class();
        let mut rtc = RtcDevice::open(root.path(), Path::new("/dev/rtc0")).unwrap();
        fs::write(root.path().join("rtc0/since_epoch"), "soon").unwrap();
        assert_eq!(
            rtc.read_time().unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
        assert_eq!(
            rtc.set_wake(at(NOW + 10)).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
    }
}
