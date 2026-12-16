use std::io;

pub trait Backlight: Send {
    fn max(&self) -> u32;
    fn set(&mut self, level: u32) -> io::Result<()>;
}
