//! USB Audio Class 1 speaker that plays to an I2S amplifier, for an RP2040 board.
//!
//! Core 1 feeds the I2S state machine from the frame ring and never waits on anything
//! else. Core 0 runs USB, the stream and feedback endpoints, the amplifier, the LED and
//! the watchdog. Wiring and amplifier facts: docs/hardware/audio.md.

#![no_std]
#![no_main]

use core::sync::atomic::{AtomicBool, AtomicI16, AtomicU8, AtomicU32, Ordering};

use embassy_executor::Spawner;
use embassy_futures::select::{Either, select};
use embassy_rp::gpio::{Input, Level, Output, Pull};
use embassy_rp::i2c::{self, I2c};
use embassy_rp::multicore::{Stack, spawn_core1};
use embassy_rp::peripherals::{DMA_CH0, I2C1, PIO0, PIO1, USB};
use embassy_rp::pio::{
    Common, Config as PioConfig, Direction, FifoJoin, Pio, PioPin, ShiftConfig, ShiftDirection,
    StateMachine,
};
use embassy_rp::pio_programs::ws2812::{PioWs2812, PioWs2812Program};
use embassy_rp::usb::{self, Driver, Endpoint, In, Out};
use embassy_rp::watchdog::{ResetReason, Watchdog};
use embassy_rp::{Peri, bind_interrupts, clocks, dma, pio};
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_sync::signal::Signal;
use embassy_time::{Duration, Instant, Ticker, Timer, with_timeout};
use embassy_usb::control::{InResponse, OutResponse, Recipient, Request, RequestType};
use embassy_usb::descriptor::{SynchronizationType, UsageType};
use embassy_usb::driver::{
    Endpoint as _, EndpointError, EndpointIn, EndpointInfo, EndpointOut, EndpointType,
};
use embassy_usb::types::InterfaceNumber;
use embassy_usb::{Builder, Handler};
use fixed::FixedU32;
use melosik_bridge_core::amp::{self, Amp, Line, Op, Seq};
use melosik_bridge_core::control::{
    self, Action, Outcome, PendingDivider, Step, Supervisor, Wanted,
};
use melosik_bridge_core::feedback::{self, Feedback};
use melosik_bridge_core::format::{self, DEFAULT_RATE, SampleFormat};
use melosik_bridge_core::indicator::{self, AmpState, Indicator, Status};
use melosik_bridge_core::ring::Ring;
use melosik_bridge_core::uac::{self, Change, Controls, Setup};
use melosik_bridge_core::{RING_FRAMES, target_frames, volume};
use smart_leds::RGB8;
use static_cell::StaticCell;

bind_interrupts!(struct Irqs {
    USBCTRL_IRQ => usb::InterruptHandler<USB>;
    PIO0_IRQ_0 => pio::InterruptHandler<PIO0>;
    PIO1_IRQ_0 => pio::InterruptHandler<PIO1>;
    I2C1_IRQ => i2c::InterruptHandler<I2C1>;
    DMA_IRQ_0 => dma::InterruptHandler<DMA_CH0>;
});

#[cfg(feature = "led-rgb")]
type LedOrder = embassy_rp::pio_programs::ws2812::Rgb;
#[cfg(not(feature = "led-rgb"))]
type LedOrder = embassy_rp::pio_programs::ws2812::Grb;

// pid.codes test PID: fine on a bench, a product needs its own.
const USB_VID: u16 = 0x1209;
const USB_PID: u16 = 0x0001;

const I2C_TIMEOUT: Duration = Duration::from_millis(20);
const WATCHDOG_TIMEOUT: Duration = Duration::from_secs(1);
/// Core 1 serves a flush or takes a divider within one frame; these only bound a dead core,
/// which the watchdog then resets.
const FLUSH_WAIT: Duration = Duration::from_millis(10);
const APPLY_WAIT: Duration = Duration::from_millis(20);

static RING: Ring<RING_FRAMES> = Ring::new();
static PENDING: PendingDivider = PendingDivider::new();
/// Rate the host asked for.
static REQ_RATE: AtomicU32 = AtomicU32::new(DEFAULT_RATE);
/// Rate the I2S clock runs at; zero while it changes, so the stream drops its packets.
static APPLIED_RATE: AtomicU32 = AtomicU32::new(DEFAULT_RATE);
static FEEDBACK: AtomicU32 = AtomicU32::new(0);
static CONFIGURED: AtomicBool = AtomicBool::new(false);
static BUS: AtomicBool = AtomicBool::new(false);
static PLAYING: AtomicBool = AtomicBool::new(false);
static VOLUME: AtomicI16 = AtomicI16::new(volume::DEFAULT);
static MUTE: AtomicBool = AtomicBool::new(false);
static AMP_STATE: AtomicU8 = AtomicU8::new(AMP_MISSING);
static CORE1_BEAT: AtomicU32 = AtomicU32::new(0);
static AMP_BEAT: AtomicU32 = AtomicU32::new(0);
/// Coalesces every change of the state above into one wake of the amplifier task.
static WAKE: Signal<CriticalSectionRawMutex, ()> = Signal::new();
/// Alternate setting of the streaming interface, which selects the sample format.
static STREAM_ALT: AtomicU8 = AtomicU8::new(0);
static ALT_CHANGED: Signal<CriticalSectionRawMutex, ()> = Signal::new();

const AMP_MISSING: u8 = 0;
const AMP_FAULT: u8 = 1;
const AMP_OK: u8 = 2;

// Watchdog registers, written raw by the panic handler, which cannot borrow the driver.
const WATCHDOG_SCRATCH0: *mut u32 = 0x4005_800C as *mut u32;
const WATCHDOG_CTRL_SET: *mut u32 = 0x4005_A000 as *mut u32;
const WATCHDOG_TRIGGER: u32 = 1 << 31;
/// Scratch 1 holds this while the firmware runs with the watchdog armed. The bootrom and
/// the flashing tools also reboot through the watchdog, and their resets must not count.
const ARMED_SCRATCH: usize = 1;
const ARMED_MAGIC: u32 = 0x4d45_4c4f;

#[embassy_executor::main]
async fn main(spawner: Spawner) {
    let p = embassy_rp::init(Default::default());
    let mut watchdog = Watchdog::new(p.WATCHDOG);
    let panics = panic_count(&mut watchdog);
    // A core halted by a debug probe would otherwise reset the chip under the debugger.
    watchdog.pause_on_debug(true);
    watchdog.start(WATCHDOG_TIMEOUT);
    watchdog.set_scratch(ARMED_SCRATCH, ARMED_MAGIC);
    let sys_hz = clocks::clk_sys_freq();
    FEEDBACK.store(feedback::seed(sys_hz, DEFAULT_RATE), Ordering::Relaxed);

    // Active-low lines: the amplifier stays disabled and muted until it is set up.
    let enable = Output::new(p.PIN_8, Level::High);
    let mute = Output::new(p.PIN_9, Level::Low);
    let error = Input::new(p.PIN_10, Pull::Up);

    let Pio {
        mut common, sm0, ..
    } = Pio::new(p.PIO0, Irqs);
    let i2s = i2s_out(&mut common, sm0, p.PIN_2, p.PIN_3, p.PIN_4, sys_hz);
    static CORE1_STACK: StaticCell<Stack<4096>> = StaticCell::new();
    spawn_core1(p.CORE1, CORE1_STACK.init(Stack::new()), move || {
        feed_i2s(i2s)
    });

    let mut i2c_cfg = i2c::Config::default();
    i2c_cfg.frequency = 100_000;
    // The internal pull-ups (50 to 80 kOhm) are only a backstop, too weak for the bus on
    // their own: the amplifier board or external resistors pull it up (README step 0).
    i2c_cfg.sda_pullup = true;
    i2c_cfg.scl_pullup = true;
    let i2c = I2c::new_async(p.I2C1, p.PIN_7, p.PIN_6, Irqs, i2c_cfg);

    let Pio {
        mut common, sm0, ..
    } = Pio::new(p.PIO1, Irqs);
    let program = PioWs2812Program::new(&mut common);
    let ws: PioWs2812<'static, PIO1, 0, 1, LedOrder> =
        PioWs2812::with_color_order(&mut common, sm0, p.DMA_CH0, Irqs, p.PIN_16, &program);
    let board_led = Output::new(p.PIN_25, Level::Low);

    let driver = Driver::new(p.USB, Irqs);
    let mut config = embassy_usb::Config::new(USB_VID, USB_PID);
    config.manufacturer = Some("Melosik");
    config.product = Some("Melosik USB-I2S bridge");
    config.max_power = 100;
    config.composite_with_iads = false;
    config.device_class = 0;
    config.device_sub_class = 0;
    config.device_protocol = 0;

    static CONFIG_DESC: StaticCell<[u8; 384]> = StaticCell::new();
    static BOS_DESC: StaticCell<[u8; 32]> = StaticCell::new();
    static CONTROL_BUF: StaticCell<[u8; 64]> = StaticCell::new();
    static HANDLER: StaticCell<UacHandler> = StaticCell::new();
    let mut builder = Builder::new(
        driver,
        config,
        CONFIG_DESC.init([0; 384]),
        BOS_DESC.init([0; 32]),
        &mut [],
        CONTROL_BUF.init([0; 64]),
    );

    let mut func = builder.function(uac::CLASS_AUDIO, uac::SUBCLASS_AUDIOCONTROL, 0);
    let mut ac = func.interface();
    let control_interface = u8::from(ac.interface_number());
    {
        let mut alt = ac.alt_setting(uac::CLASS_AUDIO, uac::SUBCLASS_AUDIOCONTROL, 0, None);
        alt.descriptor(uac::CS_INTERFACE, &uac::ac_header(control_interface + 1));
        alt.descriptor(uac::CS_INTERFACE, &uac::INPUT_TERMINAL);
        alt.descriptor(uac::CS_INTERFACE, &uac::FEATURE_UNIT);
        alt.descriptor(uac::CS_INTERFACE, &uac::OUTPUT_TERMINAL);
    }

    let mut streaming = func.interface();
    let streaming_interface = streaming.interface_number();
    // Both formats share one pair of endpoints: Linux groups alternate settings into one PCM
    // only when they use the same data endpoint. Each one is allocated once, at the largest
    // packet size, and each alternate setting declares its own wMaxPacketSize.
    let (data, fb) = {
        let mut alt0 =
            streaming.alt_setting(uac::CLASS_AUDIO, uac::SUBCLASS_AUDIOSTREAMING, 0, None);
        let data = alt0.alloc_endpoint_out(
            EndpointType::Isochronous,
            None,
            format::STREAM_PACKET_SIZE,
            1,
        );
        let fb = alt0.alloc_endpoint_in(
            EndpointType::Isochronous,
            None,
            uac::FEEDBACK_PACKET_SIZE,
            1,
        );
        (data, fb)
    };
    for fmt in SampleFormat::ALL {
        let mut alt =
            streaming.alt_setting(uac::CLASS_AUDIO, uac::SUBCLASS_AUDIOSTREAMING, 0, None);
        alt.descriptor(uac::CS_INTERFACE, &uac::AS_GENERAL);
        alt.descriptor(uac::CS_INTERFACE, &uac::format_type(fmt));
        alt.endpoint_descriptor(
            &EndpointInfo {
                max_packet_size: fmt.max_packet_size(),
                ..*data.info()
            },
            SynchronizationType::Asynchronous,
            UsageType::DataEndpoint,
            &[0, fb.info().addr.into()],
        );
        alt.descriptor(uac::CS_ENDPOINT, &uac::AS_ENDPOINT);
        alt.endpoint_descriptor(
            fb.info(),
            SynchronizationType::NoSynchronization,
            UsageType::FeedbackEndpoint,
            &[uac::FEEDBACK_REFRESH, 0],
        );
    }
    drop(func);

    let handler = HANDLER.init(UacHandler {
        controls: Controls::new(control_interface, data.info().addr.into(), DEFAULT_RATE),
        sys_hz,
        streaming_interface,
        stream_alt: 0,
        data_ep: data.info().addr.index(),
        feedback_ep: fb.info().addr.index(),
    });
    builder.handler(handler);
    let usb = builder.build();

    spawner.spawn(run_usb(usb).unwrap());
    spawner.spawn(stream(data, sys_hz).unwrap());
    spawner.spawn(send_feedback(fb).unwrap());
    spawner.spawn(led(ws, board_led, error, panics).unwrap());
    spawner.spawn(feed_watchdog(watchdog).unwrap());
    amplifier(i2c, AmpLines { enable, mute }, sys_hz).await;
}

/// The scratch registers survive a watchdog reset but not a power cycle. The panic handler
/// counts its own resets; a timeout is a hang, counted here.
fn panic_count(watchdog: &mut Watchdog) -> u32 {
    let armed = watchdog.get_scratch(ARMED_SCRATCH) == ARMED_MAGIC;
    watchdog.set_scratch(ARMED_SCRATCH, 0);
    let n = match (watchdog.reset_reason(), armed) {
        (Some(ResetReason::Forced), true) => watchdog.get_scratch(0),
        (Some(ResetReason::TimedOut), true) => watchdog.get_scratch(0).wrapping_add(1),
        _ => 0,
    };
    watchdog.set_scratch(0, n);
    n
}

/// Standard I2S on 32-bit slots, 64 BCLK per frame. DATA changes on the falling BCLK edge
/// and LRCLK one bit before the MSB. Side-set bit 0 is BCLK, bit 1 is LRCLK.
fn i2s_out(
    common: &mut Common<'static, PIO0>,
    mut sm: StateMachine<'static, PIO0, 0>,
    data: Peri<'static, impl PioPin>,
    bclk: Peri<'static, impl PioPin>,
    lrclk: Peri<'static, impl PioPin>,
    sys_hz: u32,
) -> StateMachine<'static, PIO0, 0> {
    let prg = pio::program::pio_asm!(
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
    let mut cfg = PioConfig::default();
    cfg.use_program(&loaded, &[&bclk, &lrclk]);
    cfg.set_out_pins(&[&data]);
    cfg.clock_divider = FixedU32::from_bits(format::pio_divider_q8(sys_hz, DEFAULT_RATE));
    cfg.shift_out = ShiftConfig {
        threshold: 32,
        direction: ShiftDirection::Left,
        auto_fill: true,
    };
    cfg.fifo_join = FifoJoin::TxOnly;
    sm.set_config(&cfg);
    sm.set_pin_dirs(Direction::Out, &[&data, &bclk, &lrclk]);
    sm.set_enable(true);
    sm
}

/// Busy-polls the TX FIFO on core 1, which has nothing else to do. Silence goes out
/// whenever the ring is not running, so the clocks the amplifier locks on never stop.
/// Runs from RAM: a flash cache miss while core 0 also reads flash could starve the FIFO.
#[unsafe(link_section = ".data.feed_i2s")]
#[inline(never)]
fn feed_i2s(mut sm: StateMachine<'static, PIO0, 0>) -> ! {
    let mut beat = 0u32;
    loop {
        if let Some(d) = PENDING.take_if(RING.is_idle()) {
            sm.set_clock_divider(FixedU32::from_bits(d));
            sm.clkdiv_restart();
            PENDING.applied(d);
        }
        let [l, r] = RING.pop().unwrap_or([0, 0]);
        while !sm.tx().try_push(l) {}
        while !sm.tx().try_push(r) {}
        beat = beat.wrapping_add(1);
        CORE1_BEAT.store(beat, Ordering::Relaxed);
    }
}

type UsbDevice = embassy_usb::UsbDevice<'static, Driver<'static, USB>>;

#[embassy_executor::task]
async fn run_usb(mut usb: UsbDevice) -> ! {
    usb.run().await
}

#[embassy_executor::task]
async fn stream(mut ep: Endpoint<'static, USB, Out>, sys_hz: u32) -> ! {
    let mut buf = [0u8; format::STREAM_PACKET_SIZE as usize];
    loop {
        ep.wait_enabled().await;
        FEEDBACK.store(
            feedback::seed(sys_hz, REQ_RATE.load(Ordering::Relaxed)),
            Ordering::Relaxed,
        );
        // Frames pushed before the previous stream's flush is served would be dropped.
        let _ = with_timeout(FLUSH_WAIT, async {
            while RING.flush_pending() {
                Timer::after_millis(1).await;
            }
        })
        .await;
        ALT_CHANGED.reset();
        let Some(fmt) = SampleFormat::from_alt_setting(STREAM_ALT.load(Ordering::Relaxed)) else {
            ALT_CHANGED.wait().await;
            continue;
        };
        let mut rate = 0;
        let mut target = 0;
        let mut fb = Feedback::new(0, 0);
        loop {
            // The RP2040 driver never reports a disabled OUT endpoint: a stop or a format
            // change only shows up as a new alternate setting.
            let n = match select(ep.read(&mut buf), ALT_CHANGED.wait()).await {
                Either::First(Ok(n)) => n,
                Either::First(Err(EndpointError::BufferOverflow)) => continue,
                Either::First(Err(EndpointError::Disabled)) | Either::Second(()) => break,
            };
            // No await from here to the push: the amplifier task, on the same executor,
            // cannot start a rate change in between.
            let applied = APPLIED_RATE.load(Ordering::Acquire);
            if applied == 0 || applied != REQ_RATE.load(Ordering::Relaxed) || PENDING.is_pending() {
                continue;
            }
            if applied != rate {
                rate = applied;
                target = target_frames(rate);
                let mhz = format::actual_rate_mhz(sys_hz, format::pio_divider_q8(sys_hz, rate));
                fb = Feedback::new(mhz, target);
            }
            FEEDBACK.store(fb.update(RING.level() as u32), Ordering::Relaxed);
            fmt.unpack(&buf[..n], |f| {
                RING.push(f);
            });
            RING.start_when_primed(target as usize);
            if RING.is_running() && !PLAYING.load(Ordering::Relaxed) {
                PLAYING.store(true, Ordering::Relaxed);
                WAKE.signal(());
            }
        }
        RING.request_flush();
        PLAYING.store(false, Ordering::Relaxed);
        WAKE.signal(());
    }
}

#[embassy_executor::task]
async fn send_feedback(mut ep: Endpoint<'static, USB, In>) -> ! {
    loop {
        ep.wait_enabled().await;
        while ep
            .write(&feedback::to_bytes(FEEDBACK.load(Ordering::Relaxed)))
            .await
            .is_ok()
        {}
    }
}

struct UacHandler {
    controls: Controls,
    sys_hz: u32,
    streaming_interface: InterfaceNumber,
    stream_alt: u8,
    data_ep: usize,
    feedback_ep: usize,
}

impl UacHandler {
    fn setup(req: &Request) -> Option<Setup> {
        let recipient = match (req.request_type, req.recipient) {
            (RequestType::Class, Recipient::Interface) => uac::Recipient::Interface,
            (RequestType::Class, Recipient::Endpoint) => uac::Recipient::Endpoint,
            _ => return None,
        };
        Some(Setup {
            recipient,
            request: req.request,
            value: req.value,
            index: req.index,
        })
    }

    /// embassy-usb 0.6 enables or disables an endpoint once per descriptor that lists it, in
    /// descriptor order, so an endpoint shared by alternate settings 1 and 2 ends disabled
    /// when the host selects 1. The RP2040 driver arms the buffer either way: only the enable
    /// bit is left to set. Handlers run right after that pass, before any task is polled.
    fn enable_stream_endpoints(&self) {
        if self.stream_alt == 0 {
            return;
        }
        let dpram = embassy_rp::pac::USB_DPRAM;
        dpram
            .ep_out_control(self.data_ep - 1)
            .modify(|w| w.set_enable(true));
        dpram
            .ep_in_control(self.feedback_ep - 1)
            .modify(|w| w.set_enable(true));
    }

    fn set_stream_alt(&mut self, alt: u8) {
        self.stream_alt = alt;
        STREAM_ALT.store(alt, Ordering::Relaxed);
        ALT_CHANGED.signal(());
    }
}

fn set_bus(active: bool) {
    BUS.store(active, Ordering::Relaxed);
    WAKE.signal(());
}

impl Handler for UacHandler {
    fn configured(&mut self, configured: bool) {
        CONFIGURED.store(configured, Ordering::Relaxed);
        set_bus(configured);
        if configured {
            self.enable_stream_endpoints();
        }
    }

    fn set_alternate_setting(&mut self, iface: InterfaceNumber, alt: u8) {
        if iface == self.streaming_interface {
            self.set_stream_alt(alt);
            self.enable_stream_endpoints();
        }
    }

    fn suspended(&mut self, suspended: bool) {
        set_bus(!suspended && CONFIGURED.load(Ordering::Relaxed));
    }

    fn reset(&mut self) {
        CONFIGURED.store(false, Ordering::Relaxed);
        set_bus(false);
        self.set_stream_alt(0);
    }

    fn control_out(&mut self, req: Request, data: &[u8]) -> Option<OutResponse> {
        let setup = Self::setup(&req)?;
        match self.controls.control_out(&setup, data) {
            None => Some(OutResponse::Rejected),
            Some(change) => {
                match change {
                    Some(Change::Volume(v)) => VOLUME.store(v, Ordering::Relaxed),
                    Some(Change::Mute(m)) => MUTE.store(m, Ordering::Relaxed),
                    Some(Change::Rate(r)) => {
                        REQ_RATE.store(r, Ordering::Relaxed);
                        // The host may read the feedback before the clock has moved: give
                        // it the new rate's nominal value, not the old one.
                        FEEDBACK.store(feedback::seed(self.sys_hz, r), Ordering::Relaxed);
                    }
                    None => {}
                }
                if change.is_some() {
                    WAKE.signal(());
                }
                Some(OutResponse::Accepted)
            }
        }
    }

    fn control_in<'a>(&'a mut self, req: Request, buf: &'a mut [u8]) -> Option<InResponse<'a>> {
        let setup = Self::setup(&req)?;
        Some(match self.controls.control_in(&setup, buf) {
            Some(n) => InResponse::Accepted(&buf[..n]),
            None => InResponse::Rejected,
        })
    }
}

struct AmpLines {
    enable: Output<'static>,
    mute: Output<'static>,
}

impl AmpLines {
    fn set(&mut self, line: Line, on: bool) {
        let level = if on { Level::Low } else { Level::High };
        match line {
            Line::Enable => self.enable.set_level(level),
            Line::Mute => self.mute.set_level(level),
        }
    }

    /// Silences the amplifier without I2C, which may be what failed.
    fn safe(&mut self) {
        self.set(Line::Mute, true);
        self.set(Line::Enable, false);
    }
}

type Bus = I2c<'static, I2C1, i2c::Async>;

async fn write(i2c: &mut Bus, addr: u8, reg: u8, val: u8) -> bool {
    matches!(
        with_timeout(I2C_TIMEOUT, i2c.write_async(addr, [reg, val])).await,
        Ok(Ok(()))
    )
}

async fn read(i2c: &mut Bus, addr: u8, reg: u8) -> Option<u8> {
    let mut b = [0u8];
    match with_timeout(I2C_TIMEOUT, i2c.write_read_async(addr, [reg], &mut b)).await {
        Ok(Ok(())) => Some(b[0]),
        _ => None,
    }
}

async fn run(i2c: &mut Bus, addr: u8, lines: &mut AmpLines, seq: Seq) -> Outcome {
    for op in seq.as_slice() {
        match *op {
            Op::Write(reg, val) => {
                if !write(i2c, addr, reg, val).await {
                    return Outcome::Failed;
                }
            }
            Op::DelayMs(ms) => Timer::after_millis(ms.into()).await,
            Op::Set(line, on) => lines.set(line, on),
        }
    }
    Outcome::Done
}

async fn probe(i2c: &mut Bus) -> Option<(Amp, u8)> {
    for (amp, addr) in amp::PROBE {
        if read(i2c, addr, 0).await.is_some() {
            return Some((amp, addr));
        }
    }
    None
}

async fn check(i2c: &mut Bus, amp: Amp, addr: u8, vol: i16, mute: bool) -> Outcome {
    let error = match amp.error_register() {
        Some(reg) => match read(i2c, addr, reg).await {
            Some(v) => Some(v),
            None => return Outcome::Failed,
        },
        None => None,
    };
    let mut mismatch = false;
    for &(reg, want) in amp.expected(vol, mute).as_slice() {
        match read(i2c, addr, reg).await {
            Some(v) => mismatch |= v != want,
            None => return Outcome::Failed,
        }
    }
    control::judge(error, mismatch)
}

/// The clock moves even when the amplifier does not answer: only the I2S data stops.
async fn retime(
    i2c: &mut Bus,
    powered: Option<(Amp, u8)>,
    lines: &mut AmpLines,
    sys_hz: u32,
    rate: u32,
    vol: i16,
) -> Outcome {
    let divider = format::pio_divider_q8(sys_hz, rate);
    let mut outcome = Outcome::Done;
    for step in control::handshake(powered.is_some()) {
        match step {
            Step::Mute => {
                if let Some((amp, addr)) = powered
                    && run(i2c, addr, lines, amp.output(vol, true)).await == Outcome::Failed
                {
                    lines.safe();
                    outcome = Outcome::Failed;
                }
            }
            Step::WaitMs(ms) => Timer::after_millis(ms.into()).await,
            Step::Flush => {
                APPLIED_RATE.store(0, Ordering::Release);
                PLAYING.store(false, Ordering::Relaxed);
                RING.request_flush();
            }
            Step::Publish => PENDING.publish(divider),
            Step::AwaitApplied => {
                let taken = with_timeout(APPLY_WAIT, async {
                    while !PENDING.is_applied(divider) {
                        Timer::after_millis(1).await;
                    }
                })
                .await;
                // APPLIED_RATE stays at zero so the stream keeps dropping; the lines are
                // already safe if the mute failed, and the next pass retries it all.
                if taken.is_err() {
                    return Outcome::NotApplied;
                }
            }
            Step::Seed => {
                FEEDBACK.store(feedback::seed(sys_hz, rate), Ordering::Relaxed);
                APPLIED_RATE.store(rate, Ordering::Release);
            }
        }
    }
    outcome
}

fn now_ms() -> u64 {
    Instant::now().as_millis()
}

/// Brings the amplifier to the state the USB side last published, and keeps checking
/// that it stays there. Every I2C transfer is bounded, so a stuck bus cannot stall it.
async fn amplifier(mut i2c: Bus, mut lines: AmpLines, sys_hz: u32) -> ! {
    let mut sup = Supervisor::new(DEFAULT_RATE);
    let mut found: Option<(Amp, u8)> = None;
    loop {
        AMP_BEAT.store(
            AMP_BEAT.load(Ordering::Relaxed).wrapping_add(1),
            Ordering::Relaxed,
        );
        let w = Wanted {
            bus: BUS.load(Ordering::Relaxed),
            playing: PLAYING.load(Ordering::Relaxed),
            volume: VOLUME.load(Ordering::Relaxed),
            mute: MUTE.load(Ordering::Relaxed),
            rate: REQ_RATE.load(Ordering::Relaxed),
        };
        let action = sup.next(&w, now_ms());
        let outcome = match (action, found) {
            (Action::Wait(ms), _) => {
                select(WAKE.wait(), Timer::after_millis(ms.into())).await;
                Outcome::Done
            }
            (Action::Retime { rate }, _) => {
                let powered = found.filter(|_| sup.powered());
                retime(&mut i2c, powered, &mut lines, sys_hz, rate, w.volume).await
            }
            (Action::Probe, _) => {
                found = probe(&mut i2c).await;
                if found.is_some() {
                    Outcome::Done
                } else {
                    Outcome::Failed
                }
            }
            (_, None) => Outcome::Failed,
            (Action::PowerUp { volume }, Some((amp, addr))) => {
                run(&mut i2c, addr, &mut lines, amp.power_up(volume)).await
            }
            (Action::PowerDown, Some((amp, addr))) => {
                run(&mut i2c, addr, &mut lines, amp.power_down()).await
            }
            (Action::Output { volume, mute }, Some((amp, addr))) => {
                run(&mut i2c, addr, &mut lines, amp.output(volume, mute)).await
            }
            (Action::Check { volume, mute }, Some((amp, addr))) => {
                check(&mut i2c, amp, addr, volume, mute).await
            }
        };
        if sup.report(action, outcome, now_ms()) {
            lines.safe();
        }
        let state = if sup.fault() {
            AMP_FAULT
        } else if sup.found() {
            AMP_OK
        } else {
            AMP_MISSING
        };
        AMP_STATE.store(state, Ordering::Relaxed);
    }
}

#[embassy_executor::task]
async fn led(
    mut ws: PioWs2812<'static, PIO1, 0, 1, LedOrder>,
    mut board_led: Output<'static>,
    error: Input<'static>,
    panics: u32,
) -> ! {
    let mut ind = Indicator::new(RING.underruns(), RING.overruns());
    let mut shown = None;
    let mut tick = Ticker::every(Duration::from_millis(indicator::TICK_MS.into()));
    loop {
        // The error line idles high through its pull-up when the amplifier board does not
        // bring it out.
        let amp = match AMP_STATE.load(Ordering::Relaxed) {
            AMP_MISSING => AmpState::Missing,
            AMP_OK if error.is_high() => AmpState::Ok,
            _ => AmpState::Fault,
        };
        let show = ind.step(&Status {
            usb: BUS.load(Ordering::Relaxed),
            playing: RING.is_running(),
            amp,
            panics,
            underruns: RING.underruns(),
            overruns: RING.overruns(),
        });
        // Each write costs a DMA transfer: only a change goes out.
        if shown != Some(show.rgb) {
            let [r, g, b] = show.rgb;
            ws.write(&[RGB8::new(r, g, b)]).await;
            shown = Some(show.rgb);
        }
        board_led.set_level(if show.board { Level::High } else { Level::Low });
        tick.next().await;
    }
}

/// Fed only while both cores make progress: core 1 feeding the I2S FIFO and the amplifier
/// task on core 0, whose waits are bounded.
#[embassy_executor::task]
async fn feed_watchdog(mut watchdog: Watchdog) -> ! {
    let beats = || {
        (
            CORE1_BEAT.load(Ordering::Relaxed),
            AMP_BEAT.load(Ordering::Relaxed),
        )
    };
    let mut seen = beats();
    let mut tick = Ticker::every(Duration::from_millis(100));
    loop {
        tick.next().await;
        let now = beats();
        if now.0 != seen.0 && now.1 != seen.1 {
            watchdog.feed(WATCHDOG_TIMEOUT);
            seen = now;
        }
    }
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    // SAFETY: both addresses are RP2040 watchdog registers, always mapped. Nothing else
    // writes scratch 0 after boot, and the trigger resets the whole chip.
    unsafe {
        let n = WATCHDOG_SCRATCH0.read_volatile();
        WATCHDOG_SCRATCH0.write_volatile(n.wrapping_add(1));
        WATCHDOG_CTRL_SET.write_volatile(WATCHDOG_TRIGGER);
    }
    // Before the watchdog is started the trigger may not reset: fall back on the core.
    cortex_m::peripheral::SCB::sys_reset()
}
