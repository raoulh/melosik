use std::io;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::SystemTime;

use crate::Rtc;

/// An RTC whose time is set by the test; the wake time is shared with the clones.
#[derive(Clone, Debug)]
pub struct FakeRtc {
    pub now: SystemTime,
    wake: Arc<Mutex<Option<SystemTime>>>,
}

impl Default for FakeRtc {
    fn default() -> Self {
        Self::new(SystemTime::UNIX_EPOCH)
    }
}

impl FakeRtc {
    pub fn new(now: SystemTime) -> Self {
        Self {
            now,
            wake: Arc::default(),
        }
    }

    pub fn wake(&self) -> Option<SystemTime> {
        *self.wake.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Rtc for FakeRtc {
    fn read_time(&mut self) -> io::Result<SystemTime> {
        Ok(self.now)
    }

    fn set_wake(&mut self, at: SystemTime) -> io::Result<()> {
        if at <= self.now {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "wake time not in the future",
            ));
        }
        *self.wake.lock().unwrap_or_else(PoisonError::into_inner) = Some(at);
        Ok(())
    }

    fn clear_wake(&mut self) -> io::Result<()> {
        *self.wake.lock().unwrap_or_else(PoisonError::into_inner) = None;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn wake_must_be_in_the_future() {
        let t = SystemTime::UNIX_EPOCH + Duration::from_secs(1000);
        let fake = FakeRtc::new(t);
        let mut rtc: Box<dyn Rtc> = Box::new(fake.clone());
        assert_eq!(rtc.read_time().unwrap(), t);
        assert!(rtc.set_wake(t).is_err());
        rtc.set_wake(t + Duration::from_secs(60)).unwrap();
        assert_eq!(fake.wake(), Some(t + Duration::from_secs(60)));
        rtc.clear_wake().unwrap();
        assert_eq!(fake.wake(), None);
        assert_eq!(FakeRtc::default().now, SystemTime::UNIX_EPOCH);
    }
}
