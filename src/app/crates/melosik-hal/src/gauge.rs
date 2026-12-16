use std::io;

use melosik_core::BatteryReading;

pub trait Gauge: Send {
    fn read(&mut self) -> io::Result<BatteryReading>;
}
