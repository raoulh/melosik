//! Adapters to the real bus; everything else is in the library.

mod usb;

use std::fs::OpenOptions;
use std::io::{self, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, Instant};

use melosik_bridge_update::cli::{self, Paths};
use melosik_bridge_update::device::{self, Bootloader, Seen};
use melosik_bridge_update::picoboot::Pipe;
use melosik_bridge_update::update::Board;
use rustix::fs::OFlags;
use rustix::termios::{OptionalActions, tcgetattr, tcsetattr};

struct Bus {
    start: Instant,
}

impl Board for Bus {
    fn scan(&mut self) -> Seen {
        device::scan(Path::new("/sys/bus/usb/devices"))
    }

    fn bootsel(&mut self, tty: &str) -> io::Result<()> {
        let mut port = OpenOptions::new()
            .read(true)
            .write(true)
            .custom_flags((OFlags::NOCTTY | OFlags::NONBLOCK).bits() as i32)
            .open(Path::new("/dev").join(tty))?;
        // In the default mode the kernel echoes the status lines back to the bridge as commands.
        let mut mode = tcgetattr(&port)?;
        mode.make_raw();
        tcsetattr(&port, OptionalActions::Now, &mode)?;
        port.write_all(b"\nbootsel\n")
    }

    fn open(&mut self, bootloader: &Bootloader) -> io::Result<Box<dyn Pipe>> {
        Ok(Box::new(usb::Picoboot::open(bootloader)?))
    }

    fn now(&self) -> Duration {
        self.start.elapsed()
    }

    fn sleep(&mut self, time: Duration) {
        std::thread::sleep(time);
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let paths = Paths {
        firmware: PathBuf::from("/usr/lib/melosik/bridge"),
        conf: PathBuf::from("/etc/melosik/bridge.conf"),
        tries: PathBuf::from("/data/melosik/bridge-tries"),
        data_lost: PathBuf::from("/run/data-unavailable"),
        lock: PathBuf::from("/run/melosik-bridge.lock"),
    };
    let mut bus = Bus {
        start: Instant::now(),
    };
    cli::run(&args, &paths, &mut bus, &mut io::stdout()).into()
}
