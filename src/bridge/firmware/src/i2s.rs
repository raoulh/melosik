//! I2S transmitter on one PIO state machine, shared by the bridge and the bench scan tool.

use embassy_rp::Peri;
use embassy_rp::pio::{
    Common, Config, Direction, FifoJoin, Instance, PioPin, ShiftConfig, ShiftDirection,
    StateMachine,
};
use fixed::FixedU32;
use melosik_bridge_core::format;

/// Standard I2S on 32-bit slots, 64 BCLK per frame. DATA changes on the falling BCLK edge
/// and LRCLK one bit before the MSB. Side-set bit 0 is BCLK, bit 1 is LRCLK.
pub fn start<'d, T: Instance>(
    common: &mut Common<'d, T>,
    sm: &mut StateMachine<'d, T, 0>,
    data: Peri<'d, impl PioPin + 'd>,
    bclk: Peri<'d, impl PioPin + 'd>,
    lrclk: Peri<'d, impl PioPin + 'd>,
    sys_hz: u32,
    rate: u32,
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
    let data = common.make_pio_pin(data);
    let bclk = common.make_pio_pin(bclk);
    let lrclk = common.make_pio_pin(lrclk);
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
