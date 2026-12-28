//! Order of the writes, the only thing that makes a power cut harmless.
//!
//! The RP2040 starts the flash only when the checksum of its first page holds, and else stays in
//! its bootloader, reachable over USB. So that page goes away first and comes back last, once all
//! the rest was read back: at no moment is there a mix of two firmwares the chip would start.

use crate::picoboot::{Client, Error};
use crate::uf2::{PAGE, SECTOR};

/// `keep_going` is asked before each sector: a run out of time stops there, the chip still in its
/// bootloader.
pub fn write(
    rom: &mut Client,
    data: &[u8],
    keep_going: &mut dyn FnMut() -> bool,
) -> Result<bool, Error> {
    if !keep_going() {
        return Ok(false);
    }
    rom.erase(0)?;
    check(rom, 0, &[0xff; SECTOR])?;
    for (n, sector) in data.chunks(SECTOR).enumerate().skip(1) {
        if !keep_going() {
            return Ok(false);
        }
        rom.erase(n)?;
        put(rom, n * SECTOR, sector)?;
    }
    let first = &data[..data.len().min(SECTOR)];
    if first.len() > PAGE {
        put(rom, PAGE, &first[PAGE..])?;
    }
    if let Err(e) = put(rom, 0, &first[..PAGE]) {
        // A first page that reads back wrong could still start the chip.
        let _ = rom.erase(0);
        return Err(e);
    }
    Ok(true)
}

fn put(rom: &mut Client, at: usize, data: &[u8]) -> Result<(), Error> {
    rom.write(at, data)?;
    check(rom, at, data)
}

fn check(rom: &mut Client, at: usize, expected: &[u8]) -> Result<(), Error> {
    let found = rom.read(at, expected.len())?;
    match found.iter().zip(expected).position(|(a, b)| a != b) {
        Some(n) => Err(Error::Mismatch((at + n) as u32)),
        None => Ok(()),
    }
}
