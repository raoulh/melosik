//! A bridge on a USB bus, with its flash, its boot ROM and a clock of its own.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use crate::device::{Bootloader, Bridge, Seen};
use crate::picoboot::Pipe;
use crate::uf2::tests::sample;
use crate::uf2::{FLASH_BASE, PAGE, SECTOR, boots};
use crate::update::Board;

pub struct TempDir(PathBuf);

impl TempDir {
    pub fn new(name: &str) -> Self {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let n = COUNT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("bridge-{name}-{}-{n}", std::process::id()));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op {
    Erase(usize),
    Program(usize),
    Read(usize, usize),
    Reboot,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cut {
    Before,
    Half,
    After,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Mode {
    App(Option<String>),
    Boot,
    /// Off the bus: a firmware that crashed, or no power.
    Dead,
}

pub struct World {
    pub flash: Vec<u8>,
    pub now: Duration,
    pub ops: Vec<Op>,
    pub bootsels: u32,
    pub cut: Option<(usize, Cut)>,
    pub powered: bool,
    /// Lines the bridge loses before it takes one.
    pub deaf: u32,
    pub tty: Option<&'static str>,
    pub tty_fails: bool,
    pub open_fails: bool,
    pub opens: u32,
    /// Command turned down once, and the status it leaves: 0 for an endpoint that just stalls.
    pub refuse: Option<(u8, u32)>,
    /// Pages that keep a wrong byte, and how many more times.
    pub bad_pages: BTreeMap<usize, u32>,
    /// Firmwares that go to the bootloader by themselves, or never come on the bus.
    pub broken: Vec<String>,
    pub silent: Vec<String>,
    /// Time of each operation of the flash.
    pub slow: Duration,
    /// Where the bootloader shows up.
    pub boot_port: &'static str,
    pub others: Seen,
    /// Every image the flash may hold when the chip starts it.
    known: Vec<Vec<u8>>,
    mode: Mode,
    next: Option<(Duration, Mode)>,
}

impl World {
    fn start(&mut self) -> Mode {
        if !boots(&self.flash) {
            return Mode::Boot;
        }
        let image = self
            .known
            .iter()
            .find(|image| self.flash.starts_with(image))
            .expect("the chip starts a flash that holds no whole firmware");
        let version = crate::uf2::version(image);
        let is = |list: &[String]| version.as_ref().is_some_and(|v| list.contains(v));
        if is(&self.broken) {
            Mode::Boot
        } else if is(&self.silent) {
            Mode::Dead
        } else {
            Mode::App(version)
        }
    }

    fn mode(&mut self) -> Mode {
        if !self.powered {
            return Mode::Dead;
        }
        if let Some((at, mode)) = self.next.clone() {
            if self.now < at {
                return Mode::Dead;
            }
            self.next = None;
            self.mode = mode;
        }
        self.mode.clone()
    }

    /// Runs `half` or `whole` on the flash, or neither, as the cut asks.
    fn op(
        &mut self,
        op: Op,
        half: impl FnOnce(&mut Vec<u8>),
        whole: impl FnOnce(&mut Vec<u8>),
    ) -> io::Result<()> {
        let n = self.ops.len();
        self.ops.push(op);
        self.now += self.slow;
        match self.cut {
            Some((at, cut)) if at == n => {
                match cut {
                    Cut::Before => {}
                    Cut::Half => half(&mut self.flash),
                    Cut::After => whole(&mut self.flash),
                }
                self.powered = false;
                Err(io::ErrorKind::NotConnected.into())
            }
            _ => {
                whole(&mut self.flash);
                Ok(())
            }
        }
    }

    fn erase(&mut self, sector: usize) -> io::Result<()> {
        let range = sector * SECTOR..(sector + 1) * SECTOR;
        let same = range.clone();
        self.op(
            Op::Erase(sector),
            // All the cells of a sector go up together.
            |flash| flash[range].iter_mut().for_each(|b| *b |= 0x5a),
            |flash| flash[same].fill(0xff),
        )
    }

    fn program(&mut self, page: usize, data: &[u8]) -> io::Result<()> {
        // Programming only clears bits: a page that was not erased comes out wrong.
        let and = |flash: &mut Vec<u8>, len: usize| {
            for (byte, new) in flash[page * PAGE..].iter_mut().zip(&data[..len]) {
                *byte &= new;
            }
        };
        self.op(
            Op::Program(page),
            |flash| and(flash, PAGE / 2),
            |flash| and(flash, PAGE),
        )?;
        if let Some(count) = self.bad_pages.get_mut(&page).filter(|count| **count > 0) {
            *count -= 1;
            self.flash[page * PAGE + 9] ^= 1;
        }
        Ok(())
    }
}

#[derive(Clone)]
pub struct FakeBoard(pub Rc<RefCell<World>>);

pub const PORT: &str = "1-1";

pub fn firmware(version: &str) -> Vec<u8> {
    let seed = version.bytes().fold(0u8, |a, b| a.wrapping_mul(31) ^ b);
    sample(Some(version), 40, seed)
}

/// The firmware from before the versions, longer than the others.
pub fn old_firmware() -> Vec<u8> {
    sample(None, 60, 3)
}

impl FakeBoard {
    /// A bridge that runs `flash`; `known` lists the other images it may be given.
    pub fn new(flash: Vec<u8>, known: &[Vec<u8>]) -> Self {
        let mut known = known.to_vec();
        known.push(flash.clone());
        let mut whole = vec![0xff; 32 * SECTOR];
        whole[..flash.len()].copy_from_slice(&flash);
        let mut world = World {
            flash: whole,
            now: Duration::from_secs(20),
            ops: Vec::new(),
            bootsels: 0,
            cut: None,
            powered: true,
            deaf: 0,
            tty: Some("ttyACM0"),
            tty_fails: false,
            open_fails: false,
            opens: 0,
            refuse: None,
            bad_pages: BTreeMap::new(),
            broken: Vec::new(),
            silent: Vec::new(),
            slow: Duration::from_millis(5),
            boot_port: PORT,
            others: Seen::default(),
            known,
            mode: Mode::Dead,
            next: None,
        };
        world.mode = world.start();
        Self(Rc::new(RefCell::new(world)))
    }

    /// Mains back: the chip starts on what the flash holds.
    pub fn power_on(&self) {
        let mut world = self.0.borrow_mut();
        world.powered = true;
        world.cut = None;
        world.next = None;
        world.ops.clear();
        world.mode = world.start();
    }

    pub fn unplug(&self) {
        self.0.borrow_mut().powered = false;
    }

    /// Version of the bridge on the bus.
    pub fn runs(&self) -> Option<String> {
        match self.0.borrow_mut().mode() {
            Mode::App(version) => version,
            _ => None,
        }
    }

    pub fn holds(&self, image: &[u8]) -> bool {
        self.0.borrow().flash.starts_with(image)
    }

    pub fn ops(&self) -> Vec<Op> {
        self.0.borrow().ops.clone()
    }
}

impl Board for FakeBoard {
    fn scan(&mut self) -> Seen {
        let mut world = self.0.borrow_mut();
        let mut seen = world.others.clone();
        match world.mode() {
            Mode::App(version) => seen.bridges.push(Bridge {
                port: PORT.into(),
                version,
                tty: world.tty.map(str::to_owned),
            }),
            Mode::Boot => seen.bootloaders.push(Bootloader {
                port: world.boot_port.into(),
                bus: 1,
                address: 7,
            }),
            Mode::Dead => {}
        }
        seen
    }

    fn bootsel(&mut self, tty: &str) -> io::Result<()> {
        let mut world = self.0.borrow_mut();
        assert_eq!(Some(tty), world.tty);
        world.bootsels += 1;
        if world.tty_fails {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        if world.deaf > 0 {
            world.deaf -= 1;
        } else {
            world.next = Some((world.now + Duration::from_millis(800), Mode::Boot));
        }
        Ok(())
    }

    fn open(&mut self, bootloader: &Bootloader) -> io::Result<Box<dyn Pipe>> {
        let mut world = self.0.borrow_mut();
        world.opens += 1;
        assert_eq!((bootloader.bus, bootloader.address), (1, 7));
        if world.open_fails {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        Ok(Box::new(FakeRom {
            world: Rc::clone(&self.0),
            state: State::Halted,
            token: 0,
            exclusive: false,
            xip: true,
            status: 0,
        }))
    }

    fn now(&self) -> Duration {
        self.0.borrow().now
    }

    fn sleep(&mut self, time: Duration) {
        self.0.borrow_mut().now += time;
    }
}

enum State {
    Idle,
    Halted,
    /// Address and size of the data to come.
    DataOut(usize, usize),
    DataIn(usize, usize),
    AckIn,
    AckOut,
}

/// The PICOBOOT interface, as strict as the boot ROM.
struct FakeRom {
    world: Rc<RefCell<World>>,
    state: State,
    token: u32,
    exclusive: bool,
    xip: bool,
    status: u32,
}

impl FakeRom {
    fn powered(&self) -> io::Result<()> {
        if self.world.borrow_mut().mode() == Mode::Boot {
            Ok(())
        } else {
            Err(io::ErrorKind::NotConnected.into())
        }
    }

    fn refuse(&mut self, status: u32) -> io::Result<()> {
        self.state = State::Halted;
        self.status = status;
        Err(io::ErrorKind::BrokenPipe.into())
    }

    fn command(&mut self, packet: &[u8]) -> io::Result<()> {
        let word = |at: usize| u32::from_le_bytes(packet[at..at + 4].try_into().unwrap());
        assert_eq!(packet.len(), 32);
        assert_eq!(word(0), 0x431f_d10b);
        assert!(word(4) > self.token, "a token is used once");
        self.token = word(4);
        let (id, args, len) = (packet[8], packet[9], word(12) as usize);
        let size = match id {
            0x01 => 1,
            0x02 => 12,
            0x06 => 0,
            _ => 8,
        };
        assert_eq!(args, size, "argument size of {id:#x}");
        let refuse = self.world.borrow().refuse;
        if let Some((_, status)) = refuse.filter(|(command, _)| *command == id) {
            self.world.borrow_mut().refuse = None;
            return self.refuse(status);
        }
        if matches!(id, 0x03 | 0x84 | 0x05) {
            assert!(self.exclusive, "the USB drive could write at the same time");
            assert!(!self.xip, "the flash is not reachable");
        }
        let at = word(16).wrapping_sub(FLASH_BASE) as usize;
        let end = at.saturating_add(word(20) as usize);
        let outside = end > self.world.borrow().flash.len();
        self.status = 0;
        self.state = State::AckIn;
        match id {
            0x01 => self.exclusive = packet[16] == 1,
            0x02 => {
                assert_eq!((word(16), word(20)), (0, 0), "restart on the flash");
                let mut world = self.world.borrow_mut();
                world.op(Op::Reboot, |_| {}, |_| {})?;
                let mode = world.start();
                world.next = Some((world.now + Duration::from_millis(600), mode));
            }
            0x06 => self.xip = false,
            0x03 if outside => return self.refuse(4),
            0x03 if !at.is_multiple_of(SECTOR) || !(end - at).is_multiple_of(SECTOR) => {
                return self.refuse(5);
            }
            0x03 => {
                for sector in at / SECTOR..end / SECTOR {
                    self.world.borrow_mut().erase(sector)?;
                }
            }
            0x05 | 0x84 if outside => return self.refuse(4),
            0x05 if !at.is_multiple_of(PAGE) => return self.refuse(5),
            0x05 => {
                assert_eq!(len, end - at);
                self.state = State::DataOut(at, len);
            }
            0x84 => {
                assert_eq!(len, end - at);
                self.state = State::DataIn(at, len);
            }
            _ => return self.refuse(1),
        }
        Ok(())
    }
}

impl Pipe for FakeRom {
    fn write(&mut self, data: &[u8], _: Duration) -> io::Result<()> {
        self.powered()?;
        match self.state {
            State::Idle => self.command(data),
            State::DataOut(at, len) => {
                assert_eq!(data.len(), len);
                self.state = State::AckIn;
                for (n, page) in data.chunks(PAGE).enumerate() {
                    self.world.borrow_mut().program(at / PAGE + n, page)?;
                }
                Ok(())
            }
            State::AckOut => {
                assert_eq!(data.len(), 1);
                self.state = State::Idle;
                Ok(())
            }
            State::Halted => Err(io::ErrorKind::BrokenPipe.into()),
            State::DataIn(..) | State::AckIn => panic!("write while the chip has to answer"),
        }
    }

    fn read(&mut self, len: usize, _: Duration) -> io::Result<Vec<u8>> {
        // The restart waits for its acknowledge.
        if !matches!(self.world.borrow().ops.last(), Some(Op::Reboot)) {
            self.powered()?;
        }
        match self.state {
            State::DataIn(at, size) => {
                assert_eq!(len, size);
                let mut world = self.world.borrow_mut();
                world.op(Op::Read(at, len), |_| {}, |_| {})?;
                self.state = State::AckOut;
                Ok(world.flash[at..at + len].to_vec())
            }
            State::AckIn => {
                self.state = State::Idle;
                Ok(Vec::new())
            }
            State::Halted => Err(io::ErrorKind::BrokenPipe.into()),
            State::Idle | State::DataOut(..) | State::AckOut => {
                panic!("read while the chip waits for data")
            }
        }
    }

    fn reset(&mut self) -> io::Result<()> {
        self.powered()?;
        self.state = State::Idle;
        Ok(())
    }

    fn status(&mut self) -> io::Result<u32> {
        self.powered()?;
        Ok(self.status)
    }
}
