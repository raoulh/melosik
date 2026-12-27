//! A scheduler whose uptime follows the times the test gives, as on a clock that nobody sets.
//! A time further back leaves the uptime where it is, as does [`Scheduler::jump`].

use std::ops::{Deref, DerefMut};
use std::time::{Duration, SystemTime};

use jiff::tz::TimeZone;

use super::{AlarmAction, AlarmConfig, AlarmInput, Device, Saved};

pub struct Scheduler {
    device: Device,
    uptime: Duration,
    last: Option<SystemTime>,
}

impl Scheduler {
    pub fn new(saved: Saved, cfg: AlarmConfig, tz: TimeZone) -> Self {
        Self {
            device: Device::new(saved, cfg, tz),
            uptime: Duration::ZERO,
            last: None,
        }
    }

    pub fn on_input(&mut self, input: AlarmInput, now: SystemTime) -> Vec<AlarmAction> {
        let last = self.last.unwrap_or(now);
        self.uptime += now.duration_since(last).unwrap_or_default();
        self.jump(input, now)
    }

    /// The clock is set to `now`: no time passed since the last input.
    pub fn jump(&mut self, input: AlarmInput, now: SystemTime) -> Vec<AlarmAction> {
        self.last = Some(now);
        self.device.set_uptime(self.uptime);
        self.device.on_input(input, now)
    }
}

impl Deref for Scheduler {
    type Target = Device;

    fn deref(&self) -> &Device {
        &self.device
    }
}

impl DerefMut for Scheduler {
    fn deref_mut(&mut self) -> &mut Device {
        &mut self.device
    }
}
