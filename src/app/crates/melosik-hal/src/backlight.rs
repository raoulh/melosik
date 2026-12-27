use std::io;

pub trait Backlight: Send {
    fn max(&self) -> u32;
    /// The level it has now, which something else may have set.
    fn level(&self) -> io::Result<u32>;
    fn set(&mut self, level: u32) -> io::Result<()>;
}
