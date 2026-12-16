use std::collections::VecDeque;
use std::io;

use melosik_core::BatteryReading;

use crate::Gauge;

/// Returns the readings in order, then repeats the last good one.
#[derive(Debug, Default)]
pub struct FakeGauge {
    readings: VecDeque<Result<BatteryReading, io::ErrorKind>>,
    last: Option<BatteryReading>,
}

impl FakeGauge {
    pub fn new(readings: impl IntoIterator<Item = Result<BatteryReading, io::ErrorKind>>) -> Self {
        Self {
            readings: readings.into_iter().collect(),
            last: None,
        }
    }
}

impl Gauge for FakeGauge {
    fn read(&mut self) -> io::Result<BatteryReading> {
        match self.readings.pop_front() {
            Some(Ok(r)) => {
                self.last = Some(r);
                Ok(r)
            }
            Some(Err(kind)) => Err(kind.into()),
            None => self.last.ok_or_else(|| io::ErrorKind::NotFound.into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use melosik_core::PowerSource;

    use super::*;

    #[test]
    fn readings_then_last_value() {
        let r = BatteryReading {
            voltage_mv: 12000,
            current_ma: None,
            source: PowerSource::Unknown,
            percent: 83,
        };
        let mut g = FakeGauge::default();
        assert_eq!(g.read().unwrap_err().kind(), io::ErrorKind::NotFound);
        let mut g = FakeGauge::new([Ok(r), Err(io::ErrorKind::TimedOut)]);
        assert_eq!(g.read().unwrap(), r);
        assert_eq!(g.read().unwrap_err().kind(), io::ErrorKind::TimedOut);
        assert_eq!(g.read().unwrap(), r);
    }
}
