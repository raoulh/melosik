use std::io;
use std::time::SystemTime;

pub trait Rtc: Send {
    fn set_wake(&mut self, at: SystemTime) -> io::Result<()>;
    fn clear_wake(&mut self) -> io::Result<()>;
}
