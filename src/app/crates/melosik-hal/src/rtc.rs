use std::io;
use std::time::SystemTime;

pub trait Rtc: Send {
    fn read_time(&mut self) -> io::Result<SystemTime>;
    /// One-shot wake; replaces any wake already set. A time not in the future is refused.
    fn set_wake(&mut self, at: SystemTime) -> io::Result<()>;
    fn clear_wake(&mut self) -> io::Result<()>;
}
