//! Bench tool: scans the amplifier I2C bus and reports over USB serial and the LED.
//!
//! It is not part of the product. Wiring is the bridge's: GP6 SDA, GP7 SCL, I2C1, and
//! GP1 data, GP2 BCLK, GP3 LRCLK for the I2S and watch phases. The amplifier is switched on
//! as the bridge does, with GP11 booster, GP8 enable, GP9 and GP12 mute, but stays muted.

#![no_std]
#![no_main]

use core::fmt::Write as _;

use embassy_executor::Spawner;
use embassy_rp::gpio::{Drive, Input, Level, Output, Pull};
use embassy_rp::i2c;
use embassy_rp::peripherals::{DMA_CH0, DMA_CH1, I2C1, PIN_1, PIN_2, PIN_3, PIO0, PIO1, USB};
use embassy_rp::pio::{self, Pio};
use embassy_rp::pio_programs::ws2812::{PioWs2812, PioWs2812Program};
use embassy_rp::usb::{self, Driver};
use embassy_rp::{Peri, bind_interrupts, clocks, dma};
use embassy_time::{Duration, Instant, Timer, with_timeout};
use embassy_usb::class::cdc_acm::{CdcAcmClass, State};
use embassy_usb::{Builder, UsbDevice};
use fixed::FixedU32;
use melosik_bridge_core::amp::{self, Amp, Line, Op};
use melosik_bridge_core::clocks::{self as phase, Phase, READ_AFTER_MS, SETTLE_MS, Snapshot};
use melosik_bridge_core::format;
use melosik_bridge_core::lines::{self, LineTest};
use melosik_bridge_core::scan::{
    self, Buf, Issue, Lines, MA_ADDRS, MaRegs, RECOVERY_PULSES, Report, TEXT_BYTES, Tally,
};
use melosik_bridge_core::volume;
use melosik_bridge_core::watch::{self, POLL_MS, Reread, Stats, WINDOWS, Window};
use smart_leds::RGB8;
use static_cell::StaticCell;

#[path = "../i2c_bus.rs"]
mod i2c_bus;
#[path = "../i2s.rs"]
mod i2s;

use i2c_bus::Bus;

bind_interrupts!(struct Irqs {
    USBCTRL_IRQ => usb::InterruptHandler<USB>;
    PIO0_IRQ_0 => pio::InterruptHandler<PIO0>;
    PIO1_IRQ_0 => pio::InterruptHandler<PIO1>;
    I2C1_IRQ => i2c::InterruptHandler<I2C1>;
    DMA_IRQ_0 => dma::InterruptHandler<DMA_CH0>, dma::InterruptHandler<DMA_CH1>;
});

#[cfg(feature = "led-rgb")]
type LedOrder = embassy_rp::pio_programs::ws2812::Rgb;
#[cfg(not(feature = "led-rgb"))]
type LedOrder = embassy_rp::pio_programs::ws2812::Grb;

// Written raw by the panic handler, which cannot borrow the pins.
const GPIO_OUT_CLR: *mut u32 = 0xD000_0018 as *mut u32;
/// Enable, mute and booster lines, all three safe when low.
const AMP_PINS: u32 = 1 << 8 | 1 << 9 | 1 << 11;

// pid.codes test PID, next to the bridge's 0x0001.
const USB_VID: u16 = 0x1209;
const USB_PID: u16 = 0x0002;
const PACKET: usize = 64;

const WRITE_TIMEOUT: Duration = Duration::from_millis(100);
const PERIOD: Duration = Duration::from_secs(2);
// First of the registers the scan reads.
const ERRORS_LIVE: u8 = amp::MA12070P_REGS[0];

/// Busy-waits tens of milliseconds: the USB task is starved meanwhile, which a bench tool
/// tolerates. Internal pulls stay off so only the external resistors raise the lines.
fn line_test(bus: &mut Bus) -> LineTest {
    let mut pins = bus.gpio(Pull::None);
    pins.sda.set_drive_strength(Drive::_12mA);
    pins.scl.set_drive_strength(Drive::_12mA);
    lines::run(&mut pins)
}

/// Idle levels with no pull, so a bus the target holds low reads low.
async fn idle_lines(bus: &mut Bus) -> Lines {
    let pins = bus.gpio(Pull::None);
    Timer::after_micros(100).await;
    Lines {
        sda: pins.sda.is_high(),
        scl: pins.scl.is_high(),
    }
}

/// SCL is only ever driven low or released: the pull-ups raise it.
async fn pulse_scl(bus: &mut Bus) {
    let mut pins = bus.gpio(Pull::None);
    for _ in 0..RECOVERY_PULSES {
        pins.scl.set_as_output();
        Timer::after_micros(10).await;
        pins.scl.set_as_input();
        Timer::after_micros(10).await;
    }
}

/// The I2S lines and the DMA channel that keeps the clocks running during a phase.
struct I2sOut {
    pio: Peri<'static, PIO0>,
    dma: dma::Channel<'static>,
    data: Peri<'static, PIN_1>,
    bclk: Peri<'static, PIN_2>,
    lrclk: Peri<'static, PIN_3>,
}

async fn scan_once(bus: &mut Bus) -> Report {
    let idle = idle_lines(bus).await;
    let recovered = if idle.needs_recovery() {
        pulse_scl(bus).await;
        Some(idle_lines(bus).await)
    } else {
        None
    };

    let mut tally = Tally::default();
    for addr in scan::FIRST..=scan::LAST {
        let (result, _) = bus
            .transfer(async |i2c| i2c.read_async(addr, &mut [0u8]).await)
            .await;
        tally.record(addr, result);
    }

    let mut bridge_probe = [Err(Issue::NoAck); MA_ADDRS.len()];
    let mut ma = [None; MA_ADDRS.len()];
    for (i, addr) in MA_ADDRS.into_iter().enumerate() {
        bridge_probe[i] = bus.read_reg(addr, 0).await.0;
        if tally.found().any(|a| a == addr) {
            let mut values = [Err(Issue::NoAck); amp::MA12070P_REGS.len()];
            for (v, reg) in values.iter_mut().zip(amp::MA12070P_REGS) {
                *v = bus.read_reg(addr, reg).await.0;
            }
            ma[i] = Some(MaRegs { addr, values });
        }
    }

    Report {
        uptime_ms: Instant::now().as_millis(),
        idle,
        recovered,
        tally,
        bridge_probe,
        ma,
    }
}

/// Reads the error register and the written registers; a failed read stays in the result.
async fn snapshot(bus: &mut Bus, addr: u8, want: &[(u8, u8)], after_ms: u16) -> Snapshot {
    let errors = bus.read_reg(addr, ERRORS_LIVE).await.0;
    let mut got = [Err(Issue::NoAck); amp::Regs::CAPACITY];
    for (g, (reg, _)) in got.iter_mut().zip(want) {
        *g = bus.read_reg(addr, *reg).await.0;
    }
    Snapshot::new(after_ms, errors, want, &got)
}

/// Starts the I2S clocks, applies the bridge's power-up writes and reads the amplifier back.
/// Dropping the PIO at the end stops the clocks and releases the pins.
async fn i2s_phase(bus: &mut Bus, out: &mut I2sOut, addr: u8, rate: u32) -> Phase {
    let Pio {
        mut common,
        mut sm0,
        ..
    } = Pio::new(out.pio.reborrow(), Irqs);
    i2s::start(
        &mut common,
        &mut sm0,
        out.data.reborrow(),
        out.bclk.reborrow(),
        out.lrclk.reborrow(),
        clocks::clk_sys_freq(),
        rate,
        || Drive::_4mA,
    )
    .set(true);
    // Keeps the FIFO fed with silence for far longer than a phase lasts; dropping it aborts.
    let _zeros = sm0.tx().dma_push_zeros::<u32>(&mut out.dma, 1 << 22);

    Timer::after_millis(SETTLE_MS.into()).await;
    let settled = bus.read_reg(addr, ERRORS_LIVE).await.0;

    let mut write_failed = None;
    for op in Amp::Ma12070p.power_up(volume::DEFAULT).as_slice() {
        match *op {
            Op::Write(reg, val) => {
                if let (Err(i), _) = bus.write_reg(addr, reg, val).await {
                    write_failed = Some((reg, i));
                    break;
                }
            }
            Op::DelayMs(ms) => Timer::after_millis(ms.into()).await,
            // The mute line stays held: this tool has nothing to play.
            Op::Set(..) => {}
        }
    }

    let want = Amp::Ma12070p.expected(volume::DEFAULT, true);
    let start = Instant::now();
    let mut snapshots = [Snapshot::new(0, Ok(0), &[], &[]); READ_AFTER_MS.len()];
    for (slot, ms) in snapshots.iter_mut().zip(READ_AFTER_MS) {
        Timer::at(start + Duration::from_millis(ms.into())).await;
        *slot = snapshot(bus, addr, want.as_slice(), ms).await;
    }
    Phase {
        rate,
        settled,
        write_failed,
        snapshots,
    }
}

/// Reads the error register every `POLL_MS` for the length of a window, without catching up
/// on reads a slow transfer delayed.
async fn poll(bus: &mut Bus, addr: u8, w: &Window, stats: &mut Stats) {
    let start = Instant::now();
    let end = start + Duration::from_millis(w.ms.into());
    let step = Duration::from_millis(POLL_MS.into());
    let mut next = start;
    while next < end {
        Timer::at(next).await;
        let at_ms = start.elapsed().as_millis() as u32;
        let first_at = Instant::now();
        let (result, trace) = bus.read_reg(addr, ERRORS_LIVE).await;
        stats.record(at_ms, result, &trace);
        if let Ok(first @ 1..=255) = result {
            let second_at = Instant::now();
            let (second, trace) = bus.read_reg(addr, ERRORS_LIVE).await;
            stats.record_reread(
                Reread {
                    at_ms,
                    first,
                    second,
                    gap_us: (second_at - first_at).as_micros() as u32,
                },
                &trace,
            );
        }
        next = (next + step).max(Instant::now());
    }
}

/// The error register across the clock changes of a stream start, a rate change and a stop.
/// The rate change is the bridge's: the feed stops, the divider changes, the feed restarts.
/// Read only: the amplifier stays as the last power-up left it.
async fn watch_phase(bus: &mut Bus, out: &mut I2sOut, addr: u8) -> [Stats; WINDOWS.len()] {
    let mut stats = [Stats::default(); WINDOWS.len()];
    let sys_hz = clocks::clk_sys_freq();
    poll(bus, addr, &WINDOWS[0], &mut stats[0]).await;
    {
        let Pio {
            mut common,
            mut sm0,
            ..
        } = Pio::new(out.pio.reborrow(), Irqs);
        i2s::start(
            &mut common,
            &mut sm0,
            out.data.reborrow(),
            out.bclk.reborrow(),
            out.lrclk.reborrow(),
            sys_hz,
            watch::FIRST_RATE,
            || Drive::_4mA,
        )
        .set(true);
        {
            let _zeros = sm0.tx().dma_push_zeros::<u32>(&mut out.dma, 1 << 22);
            poll(bus, addr, &WINDOWS[1], &mut stats[1]).await;
        }
        sm0.set_clock_divider(FixedU32::from_bits(format::pio_divider_q8(
            sys_hz,
            watch::SECOND_RATE,
        )));
        sm0.clkdiv_restart();
        let _zeros = sm0.tx().dma_push_zeros::<u32>(&mut out.dma, 1 << 22);
        poll(bus, addr, &WINDOWS[2], &mut stats[2]).await;
    }
    poll(bus, addr, &WINDOWS[3], &mut stats[3]).await;
    {
        let Pio {
            mut common,
            mut sm0,
            ..
        } = Pio::new(out.pio.reborrow(), Irqs);
        i2s::start(
            &mut common,
            &mut sm0,
            out.data.reborrow(),
            out.bclk.reborrow(),
            out.lrclk.reborrow(),
            sys_hz,
            watch::FIRST_RATE,
            || Drive::_2mA,
        )
        .set(true);
        {
            let _zeros = sm0.tx().dma_push_zeros::<u32>(&mut out.dma, 1 << 22);
            poll(bus, addr, &WINDOWS[4], &mut stats[4]).await;
        }
        sm0.set_enable(false);
    }
    {
        let Pio { mut common, .. } = Pio::new(out.pio.reborrow(), Irqs);
        i2s::reset_pad_drive(
            &mut common,
            out.data.reborrow(),
            out.bclk.reborrow(),
            out.lrclk.reborrow(),
        );
    }
    stats
}

#[embassy_executor::task]
async fn run_usb(mut usb: UsbDevice<'static, Driver<'static, USB>>) -> ! {
    usb.run().await
}

#[embassy_executor::main]
async fn main(spawner: Spawner) {
    let p = embassy_rp::init(Default::default());

    // GP8 drives a transistor. Never wire it straight to pin 8 of the AMP-PRO V3.2, which is
    // pulled up to 4.2 V.
    let mut enable = Output::new(p.PIN_8, Level::Low);
    let mut mute = Output::new(p.PIN_9, Level::Low);
    // The power stage of an Amp4 stays muted: dropping this output would let the pin float.
    let _amp4_mute = Output::new(p.PIN_12, Level::Low);
    let mut booster = Output::new(p.PIN_11, Level::Low);
    let error = Input::new(p.PIN_10, Pull::Up);

    let Pio {
        mut common, sm0, ..
    } = Pio::new(p.PIO1, Irqs);
    let program = PioWs2812Program::new(&mut common);
    let mut ws: PioWs2812<'static, PIO1, 0, 1, LedOrder> =
        PioWs2812::with_color_order(&mut common, sm0, p.DMA_CH0, Irqs, p.PIN_16, &program);

    let mut config = embassy_usb::Config::new(USB_VID, USB_PID);
    config.manufacturer = Some("Melosik");
    config.product = Some("Melosik I2C scan");
    config.max_power = 100;
    config.composite_with_iads = true;
    config.device_class = 0xEF;
    config.device_sub_class = 0x02;
    config.device_protocol = 0x01;

    static CONFIG_DESC: StaticCell<[u8; 256]> = StaticCell::new();
    static BOS_DESC: StaticCell<[u8; 32]> = StaticCell::new();
    static CONTROL_BUF: StaticCell<[u8; 64]> = StaticCell::new();
    static CDC_STATE: StaticCell<State> = StaticCell::new();
    let mut builder = Builder::new(
        Driver::new(p.USB, Irqs),
        config,
        CONFIG_DESC.init([0; 256]),
        BOS_DESC.init([0; 32]),
        &mut [],
        CONTROL_BUF.init([0; 64]),
    );
    let mut serial = CdcAcmClass::new(&mut builder, CDC_STATE.init(State::new()), PACKET as u16);
    spawner.spawn(run_usb(builder.build()).unwrap());

    let mut bus = Bus::new(p.I2C1, p.PIN_7, p.PIN_6);
    let mut text = Buf::<TEXT_BYTES>::new();
    let mut phase_text = Buf::<{ phase::TEXT_BYTES }>::new();
    let mut watch_text = Buf::<{ watch::TEXT_BYTES }>::new();
    let mut i2s_out = I2sOut {
        pio: p.PIO0,
        dma: dma::Channel::new(p.DMA_CH1, Irqs),
        data: p.PIN_1,
        bclk: p.PIN_2,
        lrclk: p.PIN_3,
    };
    // Without its supply and its enable the amplifier does not answer at all. It is enabled
    // here before its I2S clocks run, unlike what `START` asks for: the mute line stays held.
    // A reset of the tool may follow a powered amplifier.
    Timer::after_millis(amp::BOOSTER_REST_MS.into()).await;
    for op in amp::START {
        match op {
            Op::Set(Line::Booster, on) => booster.set_level(on.into()),
            Op::Set(Line::Enable, on) => enable.set_level(on.into()),
            Op::Set(Line::Mute, on) => mute.set_level((!on).into()),
            // Each phase starts and stops its own.
            Op::Set(Line::Clocks, _) => {}
            Op::DelayMs(ms) => Timer::after_millis(ms.into()).await,
            Op::Write(..) => {}
        }
    }
    loop {
        let line_test = line_test(&mut bus);
        let report = scan_once(&mut bus).await;
        let [r, g, b] = report.tally.led();
        ws.write(&[RGB8::new(r, g, b)]).await;

        text.clear();
        let _ = writeln!(
            text,
            "amp lines: booster=on enable=on mute-line=held error-line={}",
            if error.is_low() { "low" } else { "high" }
        );
        send(&mut serial, text.as_bytes()).await;

        text.clear();
        // The buffer drops what does not fit; a host test checks the worst line test fits.
        let _ = line_test.write(&mut text);
        let _ = report.write(&mut text);
        send(&mut serial, text.as_bytes()).await;

        let amp = report.ma.iter().flatten().next().map(|m| m.addr);
        for rate in [48_000, 44_100] {
            phase_text.clear();
            match amp {
                Some(addr) => {
                    let _ = i2s_phase(&mut bus, &mut i2s_out, addr, rate)
                        .await
                        .write(&mut phase_text);
                }
                None => {
                    let _ = phase::skipped(&mut phase_text);
                }
            }
            send(&mut serial, phase_text.as_bytes()).await;
            if amp.is_none() {
                break;
            }
        }
        watch_text.clear();
        let _ = match amp {
            Some(addr) => {
                let stats = watch_phase(&mut bus, &mut i2s_out, addr).await;
                watch::write(addr, ERRORS_LIVE, &stats, &mut watch_text)
            }
            None => watch::skipped(&mut watch_text),
        };
        send(&mut serial, watch_text.as_bytes()).await;
        Timer::after(PERIOD).await;
    }
}

/// Gives up on a host that is not reading, so the scan keeps running with nobody attached.
async fn send(serial: &mut CdcAcmClass<'static, Driver<'static, USB>>, data: &[u8]) {
    for chunk in data.chunks(PACKET) {
        if !matches!(
            with_timeout(WRITE_TIMEOUT, serial.write_packet(chunk)).await,
            Ok(Ok(()))
        ) {
            return;
        }
    }
    if data.len().is_multiple_of(PACKET) {
        let _ = with_timeout(WRITE_TIMEOUT, serial.write_packet(&[])).await;
    }
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    // A reset of the core leaves the pins as they were, the amplifier supplied and enabled.
    // SAFETY: the address is an RP2040 SIO register, always mapped, and a write to it only
    // drives the pins of the mask low.
    unsafe { GPIO_OUT_CLR.write_volatile(AMP_PINS) };
    cortex_m::peripheral::SCB::sys_reset()
}
