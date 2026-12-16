use std::collections::VecDeque;
use std::io;

use crate::LightSensor;

/// Returns the readings in order, then repeats the last good one.
#[derive(Debug, Default)]
pub struct FakeLight {
    readings: VecDeque<Result<f32, io::ErrorKind>>,
    last: Option<f32>,
}

impl FakeLight {
    pub fn new(readings: impl IntoIterator<Item = Result<f32, io::ErrorKind>>) -> Self {
        Self {
            readings: readings.into_iter().collect(),
            last: None,
        }
    }
}

impl LightSensor for FakeLight {
    fn read_lux(&mut self) -> io::Result<f32> {
        match self.readings.pop_front() {
            Some(Ok(lux)) => {
                self.last = Some(lux);
                Ok(lux)
            }
            Some(Err(kind)) => Err(kind.into()),
            None => self.last.ok_or_else(|| io::ErrorKind::NotFound.into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn readings_then_last_value() {
        let mut s = FakeLight::default();
        assert_eq!(s.read_lux().unwrap_err().kind(), io::ErrorKind::NotFound);
        let mut s = FakeLight::new([Ok(3.0), Err(io::ErrorKind::InvalidData)]);
        assert_eq!(s.read_lux().unwrap(), 3.0);
        assert_eq!(s.read_lux().unwrap_err().kind(), io::ErrorKind::InvalidData);
        assert_eq!(s.read_lux().unwrap(), 3.0);
    }
}
