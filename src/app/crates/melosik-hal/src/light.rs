use std::io;

pub trait LightSensor: Send {
    fn read_lux(&mut self) -> io::Result<f32>;
}
