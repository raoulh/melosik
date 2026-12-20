//! I2S transmitter on one PIO state machine, shared by the bridge and the bench scan tool.

use embassy_rp::Peri;
use embassy_rp::gpio::Drive;
use embassy_rp::pio::{
    Common, Config, Direction, FifoJoin, Instance, PioPin, ShiftConfig, ShiftDirection,
    StateMachine,
};
use fixed::FixedU32;
use melosik_bridge_core::format;

/// Standard I2S on 32-bit slots, 64 BCLK per frame. DATA changes on the falling BCLK edge
/// and LRCLK one bit before the MSB. Side-set bit 0 is BCLK, bit 1 is LRCLK. The pads are
/// set to `drive_ma` (2, 4, 8 or 12; anything else panics); embassy leaves them at 4 mA with a slow slew.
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
    drive_ma: u8,
) {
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
        pin.set_drive_strength(pad(drive_ma));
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
    sm.set_pin_dirs(Direction::Out, &[&data, &bclk, &lrclk]);
    sm.set_enable(true);
}

/// Puts the three pads back to the 4 mA default; `make_pio_pin` resets the pad and a dropped
/// pin keeps the previous drive.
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

fn pad(drive_ma: u8) -> Drive {
    match drive_ma {
        2 => Drive::_2mA,
        4 => Drive::_4mA,
        8 => Drive::_8mA,
        12 => Drive::_12mA,
        _ => panic!("RP2040 pads drive 2, 4, 8 or 12 mA"),
    }
}
