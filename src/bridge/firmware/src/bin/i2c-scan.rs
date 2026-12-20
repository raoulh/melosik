//! Bench tool: scans the amplifier I2C bus and reports over USB serial and the LED.
//!
//! It is not part of the product. Wiring is the bridge's: GP6 SDA, GP7 SCL, I2C1, and
//! GP2 data, GP3 BCLK, GP4 LRCLK for the I2S phase.

#![no_std]
#![no_main]

use embassy_executor::Spawner;
use embassy_rp::gpio::{Drive, Flex, Input, Pull};
use embassy_rp::i2c::{self, I2c};
use embassy_rp::peripherals::{
    DMA_CH0, DMA_CH1, I2C1, PIN_2, PIN_3, PIN_4, PIN_6, PIN_7, PIO0, PIO1, USB,
};
use embassy_rp::pio::{self, Pio};
use embassy_rp::pio_programs::ws2812::{PioWs2812, PioWs2812Program};
use embassy_rp::usb::{self, Driver};
use embassy_rp::{Peri, bind_interrupts, clocks, dma};
use embassy_time::{Duration, Instant, Timer, block_for, with_timeout};
use embassy_usb::class::cdc_acm::{CdcAcmClass, State};
use embassy_usb::{Builder, UsbDevice};
use melosik_bridge_core::amp::{self, Amp, Op};
use melosik_bridge_core::clocks::{self as phase, Phase, READ_AFTER_MS, SETTLE_MS, Snapshot};
use melosik_bridge_core::lines::{self, Line, LineTest, Pins};
use melosik_bridge_core::scan::{
    self, Buf, Issue, Lines, MA_ADDRS, MaRegs, RECOVERY_PULSES, Report, TEXT_BYTES, Tally,
};
use melosik_bridge_core::volume;
use smart_leds::RGB8;
use static_cell::StaticCell;

#[path = "../i2s.rs"]
mod i2s;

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

// pid.codes test PID, next to the bridge's 0x0001.
const USB_VID: u16 = 0x1209;
const USB_PID: u16 = 0x0002;
const PACKET: usize = 64;

const I2C_TIMEOUT: Duration = Duration::from_millis(20);
const WRITE_TIMEOUT: Duration = Duration::from_millis(100);
const PERIOD: Duration = Duration::from_secs(2);
// First of the registers the scan reads.
const ERRORS_LIVE: u8 = amp::MA12070P_REGS[0];

struct Bus {
    i2c: Peri<'static, I2C1>,
    scl: Peri<'static, PIN_7>,
    sda: Peri<'static, PIN_6>,
}

/// Both lines as plain GPIO, open drain by hand: low is an output, released is an input.
struct GpioLines<'a> {
    sda: Flex<'a>,
    scl: Flex<'a>,
}

impl Pins for GpioLines<'_> {
    fn drive_low(&mut self, line: Line) {
        self.pin(line).set_as_output();
    }

    fn release(&mut self, line: Line) {
        self.pin(line).set_as_input();
    }

    fn is_high(&mut self, line: Line) -> bool {
        self.pin(line).is_high()
    }

    fn now_us(&mut self) -> u32 {
        Instant::now().as_micros() as u32
    }

    fn delay_us(&mut self, us: u32) {
        block_for(Duration::from_micros(u64::from(us)));
    }
}

impl<'a> GpioLines<'a> {
    fn pin(&mut self, line: Line) -> &mut Flex<'a> {
        match line {
            Line::Sda => &mut self.sda,
            Line::Scl => &mut self.scl,
        }
    }
}

impl Bus {
    /// Busy-waits tens of milliseconds: the USB task is starved meanwhile, which a bench
    /// tool tolerates. Internal pulls stay off so only the external resistors raise the lines.
    fn line_test(&mut self) -> LineTest {
        let mut pins = GpioLines {
            sda: Flex::new(self.sda.reborrow()),
            scl: Flex::new(self.scl.reborrow()),
        };
        for pin in [&mut pins.sda, &mut pins.scl] {
            pin.set_pull(Pull::None);
            pin.set_drive_strength(Drive::_12mA);
            pin.set_low();
            pin.set_as_input();
        }
        lines::run(&mut pins)
    }

    /// Idle levels with no pull, so a bus the target holds low reads low.
    async fn lines(&mut self) -> Lines {
        let sda = Input::new(self.sda.reborrow(), Pull::None);
        let scl = Input::new(self.scl.reborrow(), Pull::None);
        Timer::after_micros(100).await;
        Lines {
            sda: sda.is_high(),
            scl: scl.is_high(),
        }
    }

    /// SCL is only ever driven low or released: the pull-ups raise it.
    async fn pulse_scl(&mut self) {
        let mut scl = Flex::new(self.scl.reborrow());
        scl.set_low();
        for _ in 0..RECOVERY_PULSES {
            scl.set_as_output();
            Timer::after_micros(10).await;
            scl.set_as_input();
            Timer::after_micros(10).await;
        }
    }

    /// A fresh controller per transfer: after a timeout the previous one may be mid-transfer.
    fn open(&mut self) -> I2c<'_, I2C1, i2c::Async> {
        let mut cfg = i2c::Config::default();
        cfg.frequency = 100_000;
        // Backstop only, as in the bridge: the amplifier board or external resistors pull up.
        cfg.sda_pullup = true;
        cfg.scl_pullup = true;
        I2c::new_async(
            self.i2c.reborrow(),
            self.scl.reborrow(),
            self.sda.reborrow(),
            Irqs,
            cfg,
        )
    }

    async fn read(&mut self, addr: u8) -> Result<(), Issue> {
        let mut b = [0u8];
        let mut i2c = self.open();
        outcome(with_timeout(I2C_TIMEOUT, i2c.read_async(addr, &mut b)).await)
    }

    async fn write(&mut self, addr: u8, reg: u8, val: u8) -> Result<(), Issue> {
        let mut i2c = self.open();
        outcome(with_timeout(I2C_TIMEOUT, i2c.write_async(addr, [reg, val])).await)
    }

    async fn write_read(&mut self, addr: u8, reg: u8) -> Result<u8, Issue> {
        let mut b = [0u8];
        let mut i2c = self.open();
        outcome(with_timeout(I2C_TIMEOUT, i2c.write_read_async(addr, [reg], &mut b)).await)
            .map(|()| b[0])
    }
}

/// The I2S lines and the DMA channel that keeps the clocks running during a phase.
struct I2sOut {
    pio: Peri<'static, PIO0>,
    dma: dma::Channel<'static>,
    data: Peri<'static, PIN_2>,
    bclk: Peri<'static, PIN_3>,
    lrclk: Peri<'static, PIN_4>,
}

fn outcome<T>(r: Result<Result<T, i2c::Error>, embassy_time::TimeoutError>) -> Result<T, Issue> {
    match r {
        Ok(Ok(v)) => Ok(v),
        Ok(Err(i2c::Error::Abort(i2c::AbortReason::NoAcknowledge))) => Err(Issue::NoAck),
        Ok(Err(i2c::Error::Abort(i2c::AbortReason::ArbitrationLoss))) => {
            Err(Issue::ArbitrationLoss)
        }
        Ok(Err(_)) => Err(Issue::Other),
        Err(_) => Err(Issue::Timeout),
    }
}

async fn scan_once(bus: &mut Bus) -> Report {
    let idle = bus.lines().await;
    let recovered = if idle.needs_recovery() {
        bus.pulse_scl().await;
        Some(bus.lines().await)
    } else {
        None
    };

    let mut tally = Tally::default();
    for addr in scan::FIRST..=scan::LAST {
        tally.record(addr, bus.read(addr).await);
    }

    let mut bridge_probe = [Err(Issue::NoAck); MA_ADDRS.len()];
    let mut ma = [None; MA_ADDRS.len()];
    for (i, addr) in MA_ADDRS.into_iter().enumerate() {
        bridge_probe[i] = bus.write_read(addr, 0).await;
        if tally.found().any(|a| a == addr) {
            let mut values = [Err(Issue::NoAck); amp::MA12070P_REGS.len()];
            for (v, reg) in values.iter_mut().zip(amp::MA12070P_REGS) {
                *v = bus.write_read(addr, reg).await;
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
    let errors = bus.write_read(addr, ERRORS_LIVE).await;
    let mut got = [Err(Issue::NoAck); amp::Regs::CAPACITY];
    for (g, (reg, _)) in got.iter_mut().zip(want) {
        *g = bus.write_read(addr, *reg).await;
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
    );
    // Keeps the FIFO fed with silence for far longer than a phase lasts; dropping it aborts.
    let _zeros = sm0.tx().dma_push_zeros::<u32>(&mut out.dma, 1 << 22);

    Timer::after_millis(SETTLE_MS.into()).await;
    let settled = bus.write_read(addr, ERRORS_LIVE).await;

    let mut write_failed = None;
    for op in Amp::Ma12070p.power_up(volume::DEFAULT).as_slice() {
        match *op {
            Op::Write(reg, val) => {
                if let Err(i) = bus.write(addr, reg, val).await {
                    write_failed = Some((reg, i));
                    break;
                }
            }
            Op::DelayMs(ms) => Timer::after_millis(ms.into()).await,
            // The lines stay inputs: the amplifier board owns them.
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

#[embassy_executor::task]
async fn run_usb(mut usb: UsbDevice<'static, Driver<'static, USB>>) -> ! {
    usb.run().await
}

#[embassy_executor::main]
async fn main(spawner: Spawner) {
    let p = embassy_rp::init(Default::default());

    // The amplifier board may pull these up to 4.2 V: never drive them.
    let _hands_off = (
        Input::new(p.PIN_8, Pull::None),
        Input::new(p.PIN_9, Pull::None),
        Input::new(p.PIN_10, Pull::None),
        Input::new(p.PIN_11, Pull::None),
    );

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

    let mut bus = Bus {
        i2c: p.I2C1,
        scl: p.PIN_7,
        sda: p.PIN_6,
    };
    let mut text = Buf::<TEXT_BYTES>::new();
    let mut phase_text = Buf::<{ phase::TEXT_BYTES }>::new();
    let mut i2s_out = I2sOut {
        pio: p.PIO0,
        dma: dma::Channel::new(p.DMA_CH1, Irqs),
        data: p.PIN_2,
        bclk: p.PIN_3,
        lrclk: p.PIN_4,
    };
    loop {
        let line_test = bus.line_test();
        let report = scan_once(&mut bus).await;
        let [r, g, b] = report.tally.led();
        ws.write(&[RGB8::new(r, g, b)]).await;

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
    cortex_m::peripheral::SCB::sys_reset()
}
