//! I2S transmitter on one PIO state machine, shared by the bridge and the bench scan tool.

use embassy_rp::Peri;
use embassy_rp::gpio::Drive;
use embassy_rp::pac;
use embassy_rp::pac::io::vals::Outover;
use embassy_rp::pio::{
    Common, Config, Direction, FifoJoin, Instance, PioPin, ShiftConfig, ShiftDirection,
    StateMachine,
};
use fixed::FixedU32;
use melosik_bridge_core::format;

/// Holds the three pads low behind the state machine, which keeps running: whoever feeds it
/// and paces the host on it sees no difference.
pub struct Gate {
    pins: [u8; 3],
}

impl Gate {
    pub fn set(&mut self, open: bool) {
        let over = if open { Outover::NORMAL } else { Outover::LOW };
        for pin in self.pins {
            pac::IO_BANK0
                .gpio(pin.into())
                .ctrl()
                .modify(|w| w.set_outover(over));
        }
    }
}

/// Standard I2S on 32-bit slots, 64 BCLK per frame. DATA changes on the falling BCLK edge
/// and LRCLK one bit before the MSB. Side-set bit 0 is BCLK, bit 1 is LRCLK. The pads are
/// set to `drive()`, a closure because `Drive` is neither `Copy` nor `Clone`; embassy leaves
/// them at 2 mA with a slow slew. The pads stay low until the gate returned is opened.
#[allow(
    clippy::too_many_arguments,
    reason = "the pins and clocks are passed one by one; a struct would only wrap them"
)]
pub fn start<'d, T: Instance>(
    common: &mut Common<'d, T>,
    sm: &mut StateMachine<'d, T, 0>,
    data: Peri<'d, impl PioPin + 'd>,
    bclk: Peri<'d, impl PioPin + 'd>,
    lrclk: Peri<'d, impl PioPin + 'd>,
    sys_hz: u32,
    rate: u32,
    drive: impl Fn() -> Drive,
) -> Gate {
    let prg = embassy_rp::pio::program::pio_asm!(
        ".side_set 2",
        "    set x, 30          side 0b01",
        "left_data:",
        "    out pins, 1        side 0b00",
        "    jmp x-- left_data  side 0b01",
        "    out pins, 1        side 0b10",
        "    set x, 30          side 0b11",
        "right_data:",
        "    out pins, 1        side 0b10",
        "    jmp x-- right_data side 0b11",
        "    out pins, 1        side 0b00",
    );
    let loaded = common.load_program(&prg.program);
    let mut data = common.make_pio_pin(data);
    let mut bclk = common.make_pio_pin(bclk);
    let mut lrclk = common.make_pio_pin(lrclk);
    for pin in [&mut data, &mut bclk, &mut lrclk] {
        pin.set_drive_strength(drive());
    }
    let mut cfg = Config::default();
    cfg.use_program(&loaded, &[&bclk, &lrclk]);
    cfg.set_out_pins(&[&data]);
    cfg.clock_divider = FixedU32::from_bits(format::pio_divider_q8(sys_hz, rate));
    cfg.shift_out = ShiftConfig {
        threshold: 32,
        direction: ShiftDirection::Left,
        auto_fill: true,
    };
    cfg.fifo_join = FifoJoin::TxOnly;
    sm.set_config(&cfg);
    let mut gate = Gate {
        pins: [data.pin(), bclk.pin(), lrclk.pin()],
    };
    // After `make_pio_pin`, which clears the override, and before the pads are driven.
    gate.set(false);
    sm.set_pin_dirs(Direction::Out, &[&data, &bclk, &lrclk]);
    sm.set_enable(true);
    gate
}

/// Puts the three pads back to the 2 mA that `make_pio_pin` leaves; a dropped pin keeps the
/// previous drive. It does not set the 4 mA of the clocks, which `start` does.
#[allow(dead_code, reason = "used by the i2c-scan image only")]
pub fn reset_pad_drive<'d, T: Instance>(
    common: &mut Common<'d, T>,
    data: Peri<'d, impl PioPin + 'd>,
    bclk: Peri<'d, impl PioPin + 'd>,
    lrclk: Peri<'d, impl PioPin + 'd>,
) {
    let _ = (
        common.make_pio_pin(data),
        common.make_pio_pin(bclk),
        common.make_pio_pin(lrclk),
    );
}
