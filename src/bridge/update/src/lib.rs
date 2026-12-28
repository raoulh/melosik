//! Keeps the USB to I2S bridge at the firmware the board image carries, over USB.

pub mod cli;
pub mod device;
#[cfg(test)]
pub mod fake;
pub mod flash;
pub mod image;
pub mod picoboot;
pub mod tries;
pub mod uf2;
pub mod update;
