//! Hardware-free part of the USB to I2S bridge firmware, tested on the host.

#![cfg_attr(not(test), no_std)]

pub mod amp;
pub mod bus;
pub mod clocks;
pub mod command;
pub mod control;
pub mod diag;
pub mod feedback;
pub mod format;
pub mod hid;
pub mod indicator;
pub mod lines;
pub mod mute_pin;
pub mod panel;
pub mod ring;
pub mod scan;
pub mod start;
pub mod uac;
pub mod version;
pub mod volume;
pub mod watch;

/// Depth the ring is filled to before playing, and that the feedback holds it at. It is
/// part of the output delay the player reports: three USB frames, so one late or lost
/// packet does not underrun.
pub const BUFFER_TARGET_US: u32 = 3000;

/// Ring capacity in frames: about 21 ms at 48 kHz, room for the feedback to settle.
pub const RING_FRAMES: usize = 1024;

pub fn target_frames(rate: u32) -> u32 {
    (u64::from(rate) * u64::from(BUFFER_TARGET_US) / 1_000_000) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn target_fits_in_ring() {
        assert_eq!(target_frames(48_000), 144);
        assert_eq!(target_frames(44_100), 132);
        for r in format::RATES {
            assert!((target_frames(r) as usize) * 4 < RING_FRAMES);
        }
    }
}
