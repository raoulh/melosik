//! PICOBOOT, the vendor interface of the RP2040 boot ROM (RP2040 datasheet, 2.8.5).

use std::fmt;
use std::io;
use std::time::Duration;

use crate::uf2::{FLASH_BASE, SECTOR};

const MAGIC: u32 = 0x431f_d10b;
const EXCLUSIVE_ACCESS: u8 = 0x01;
const REBOOT: u8 = 0x02;
const FLASH_ERASE: u8 = 0x03;
const WRITE: u8 = 0x05;
const EXIT_XIP: u8 = 0x06;
/// Bit 7 of a command: its data goes from the chip to the host.
const IN: u8 = 0x80;
const READ: u8 = 0x04 | IN;

/// Longest answer of the boot ROM: the W25Q16JV of the Pico takes up to 400 ms to erase a
/// sector and 3 ms to program a page.
const TIMEOUT: Duration = Duration::from_secs(3);
/// Leaves the acknowledge the time to come out before the chip restarts.
const REBOOT_DELAY_MS: u32 = 100;

/// The two bulk endpoints of the interface, and its two control requests.
pub trait Pipe {
    fn write(&mut self, data: &[u8], timeout: Duration) -> io::Result<()>;
    fn read(&mut self, len: usize, timeout: Duration) -> io::Result<Vec<u8>>;
    /// Clears a halted endpoint and drops a command left half way.
    fn reset(&mut self) -> io::Result<()>;
    /// Status code of the last command.
    fn status(&mut self) -> io::Result<u32>;
}

#[derive(Debug)]
pub enum Error {
    Usb(&'static str, io::Error),
    Refused(&'static str, u32),
    /// The flash does not read back what was written there.
    Mismatch(u32),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Usb(what, e) => write!(f, "{what}: {e}"),
            Self::Refused(what, status) => {
                write!(f, "{what}: refused by the bootloader, status {status}")
            }
            Self::Mismatch(at) => write!(f, "the flash reads back wrong at {at:#x}"),
        }
    }
}

pub struct Client {
    pipe: Box<dyn Pipe>,
    token: u32,
}

impl Client {
    /// Takes the flash for itself: the USB drive of the bootloader can no longer write to it.
    pub fn new(pipe: Box<dyn Pipe>) -> Result<Self, Error> {
        let mut client = Self { pipe, token: 0 };
        client.pipe.reset().map_err(|e| Error::Usb("reset", e))?;
        client.command("exclusive access", EXCLUSIVE_ACCESS, &[1], &[], 0)?;
        client.command("exit XIP", EXIT_XIP, &[], &[], 0)?;
        Ok(client)
    }

    fn command(
        &mut self,
        what: &'static str,
        id: u8,
        args: &[u8],
        out: &[u8],
        len: usize,
    ) -> Result<Vec<u8>, Error> {
        self.token += 1;
        let mut packet = [0u8; 32];
        packet[..4].copy_from_slice(&MAGIC.to_le_bytes());
        packet[4..8].copy_from_slice(&self.token.to_le_bytes());
        packet[8] = id;
        packet[9] = args.len() as u8;
        packet[12..16].copy_from_slice(&((out.len() + len) as u32).to_le_bytes());
        packet[16..16 + args.len()].copy_from_slice(args);
        self.exchange(id, &packet, out, len).map_err(|e| {
            // A command the boot ROM turns down halts the endpoints: the reason is in the status.
            match self.pipe.status() {
                Ok(status) if status != 0 => Error::Refused(what, status),
                _ => Error::Usb(what, e),
            }
        })
    }

    fn exchange(&mut self, id: u8, packet: &[u8], out: &[u8], len: usize) -> io::Result<Vec<u8>> {
        self.pipe.write(packet, TIMEOUT)?;
        let mut data = Vec::new();
        if !out.is_empty() {
            self.pipe.write(out, TIMEOUT)?;
        }
        if len > 0 {
            data = self.pipe.read(len, TIMEOUT)?;
            if data.len() != len {
                return Err(io::ErrorKind::UnexpectedEof.into());
            }
        }
        // The acknowledge goes against the data. The boot ROM ignores its content; one byte, as
        // picotool does, rather than an empty packet.
        if id & IN == 0 {
            self.pipe.read(1, TIMEOUT)?;
        } else {
            self.pipe.write(&[0], TIMEOUT)?;
        }
        Ok(data)
    }

    pub fn erase(&mut self, sector: usize) -> Result<(), Error> {
        let args = range(sector * SECTOR, SECTOR);
        self.command("erase", FLASH_ERASE, &args, &[], 0).map(drop)
    }

    pub fn write(&mut self, at: usize, data: &[u8]) -> Result<(), Error> {
        self.command("write", WRITE, &range(at, data.len()), data, 0)
            .map(drop)
    }

    pub fn read(&mut self, at: usize, len: usize) -> Result<Vec<u8>, Error> {
        self.command("read", READ, &range(at, len), &[], len)
    }

    /// Restarts the chip on its flash.
    pub fn reboot(&mut self) -> Result<(), Error> {
        let mut args = [0u8; 12];
        args[8..].copy_from_slice(&REBOOT_DELAY_MS.to_le_bytes());
        self.command("reboot", REBOOT, &args, &[], 0).map(drop)
    }
}

fn range(at: usize, len: usize) -> [u8; 8] {
    let mut args = [0u8; 8];
    args[..4].copy_from_slice(&(FLASH_BASE + at as u32).to_le_bytes());
    args[4..].copy_from_slice(&(len as u32).to_le_bytes());
    args
}
