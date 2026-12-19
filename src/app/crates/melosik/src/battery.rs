//! The battery charge as shown: the gauge percent follows the voltage, which sags under the
//! amplifier's peaks, so readings taken while the current moves are left out.

use std::collections::VecDeque;

use melosik_core::BatteryReading;

/// Readings averaged; with a 30 s poll, about four minutes.
pub const WINDOW: usize = 8;
/// A current step larger than this between two readings is a load change, not the charge.
pub const STABLE_MA: i32 = 150;

#[derive(Default)]
pub struct Smoothed {
    percents: VecDeque<u8>,
    last_ma: Option<i32>,
}

impl Smoothed {
    pub fn push(&mut self, reading: &BatteryReading) -> Option<u8> {
        let stable = match (self.last_ma, reading.current_ma) {
            (Some(before), Some(now)) => before.abs_diff(now) <= STABLE_MA.unsigned_abs(),
            _ => true,
        };
        self.last_ma = reading.current_ma;
        if stable {
            if self.percents.len() == WINDOW {
                self.percents.pop_front();
            }
            self.percents.push_back(reading.percent.min(100));
        }
        self.percent()
    }

    pub fn percent(&self) -> Option<u8> {
        let n = u32::try_from(self.percents.len()).ok().filter(|n| *n > 0)?;
        let sum: u32 = self.percents.iter().map(|p| u32::from(*p)).sum();
        u8::try_from((sum + n / 2) / n).ok()
    }
}

#[cfg(test)]
mod tests;
