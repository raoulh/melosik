//! USB Audio Class 1 speaker that plays to an I2S amplifier, for an RP2040 board.
//!
//! Core 1 feeds the I2S state machine from the frame ring and never waits on anything
//! else. Core 0 runs USB, the stream and feedback endpoints, the amplifier, the LED and
//! the watchdog. Wiring and amplifier facts: docs/hardware/audio.md.

#![no_std]
#![no_main]

use core::cell::Cell;
use core::fmt::Write as _;
use core::sync::atomic::{AtomicBool, AtomicI16, AtomicU8, AtomicU32, Ordering};

use embassy_executor::Spawner;
use embassy_futures::poll_once;
use embassy_futures::select::{Either, select};
use embassy_rp::gpio::{Drive, Input, Level, Output, Pull};
use embassy_rp::i2c;
use embassy_rp::multicore::{Stack, spawn_core1};
use embassy_rp::peripherals::{DMA_CH0, I2C1, PIO0, PIO1, USB};
use embassy_rp::pio::{Pio, StateMachine};
use embassy_rp::pio_programs::ws2812::{PioWs2812, PioWs2812Program};
use embassy_rp::usb::{self, Driver, Endpoint, In, Out};
use embassy_rp::watchdog::{ResetReason, Watchdog};
use embassy_rp::{bind_interrupts, clocks, dma, pio};
use embassy_sync::blocking_mutex::Mutex;
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_sync::channel::Channel;
use embassy_sync::signal::Signal;
use embassy_time::{Duration, Instant, Ticker, Timer, with_timeout};
use embassy_usb::class::cdc_acm::{self, CdcAcmClass, ControlChanged, Receiver, Sender};
use embassy_usb::class::hid::{self as usb_hid, HidBootProtocol, HidSubclass, HidWriter};
use embassy_usb::control::{InResponse, OutResponse, Recipient, Request, RequestType};
use embassy_usb::descriptor::{SynchronizationType, UsageType};
use embassy_usb::driver::{
    Endpoint as _, EndpointError, EndpointIn, EndpointInfo, EndpointOut, EndpointType,
};
use embassy_usb::types::InterfaceNumber;
use embassy_usb::{Builder, Handler};
use fixed::FixedU32;
use melosik_bridge_core::amp::{self, Amp, Line, Lines, Op, Seq};
use melosik_bridge_core::bus::Trace;
use melosik_bridge_core::command::{self, Clear, Unrestored};
use melosik_bridge_core::control::{
    self, Action, Outcome, PendingDivider, Step, Stream, Supervisor, Wanted,
};
use melosik_bridge_core::diag::{
    self, AmpView, Command, CommandReader, Dump, Note, Read, Readings, Refusal, Tracker, View,
};
use melosik_bridge_core::feedback::{self, Feedback};
use melosik_bridge_core::format::{self, DEFAULT_RATE, SampleFormat};
use melosik_bridge_core::hid::{self, REPORT_DESCRIPTOR, REPORT_LEN};
use melosik_bridge_core::indicator::{self, AmpState, Indicator, Status};
use melosik_bridge_core::mute_pin::MutePin;
use melosik_bridge_core::panel::{Contacts, Panel, SAMPLE_US};
use melosik_bridge_core::ring::Ring;
use melosik_bridge_core::scan::Buf;
use melosik_bridge_core::uac::{self, Change, Controls, Setup};
use melosik_bridge_core::{RING_FRAMES, start, target_frames, version, volume};
use smart_leds::RGB8;
use static_cell::StaticCell;

mod i2c_bus;
mod i2s;

use i2c_bus::Bus;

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

const VERSION: &str = env!("BRIDGE_VERSION");
static VERSION_MARK: [u8; version::marked_len(VERSION)] = version::marked(VERSION);
const CONTROL_BYTES: usize = 64;
// The serial number goes out as a UTF-16 string descriptor, built in the control buffer.
const _: () = assert!(2 + 2 * VERSION.len() <= CONTROL_BYTES);

const WATCHDOG_TIMEOUT: Duration = Duration::from_secs(1);
const SERIAL_PACKET: usize = 64;
/// A host that holds DTR but reads nothing costs at most this per packet.
const SERIAL_WRITE_TIMEOUT: Duration = Duration::from_millis(100);
const LINE_PERIOD: Duration = Duration::from_secs(1);
const ACCUMULATOR_MS: u64 = 1000;
/// Core 1 serves a flush or takes a divider within one frame; these only bound a dead core,
/// which the watchdog then resets.
const FLUSH_WAIT: Duration = Duration::from_millis(10);
const APPLY_WAIT: Duration = Duration::from_millis(20);
const ERROR_POLL: Duration = Duration::from_millis(10);
/// Shortest time between two counted edges of the error line: an oscillating line would
/// otherwise take the core from the USB audio.
const ERROR_HOLDOFF: Duration = Duration::from_millis(1);

static RING: Ring<RING_FRAMES> = Ring::new();
static PENDING: PendingDivider = PendingDivider::new();
/// Rate the host asked for.
static REQ_RATE: AtomicU32 = AtomicU32::new(DEFAULT_RATE);
/// Rate the I2S clock runs at; zero while it changes, so the stream drops its packets.
static APPLIED_RATE: AtomicU32 = AtomicU32::new(DEFAULT_RATE);
static FEEDBACK: AtomicU32 = AtomicU32::new(0);
static CONFIGURED: AtomicBool = AtomicBool::new(false);
static BUS: AtomicBool = AtomicBool::new(false);
/// Changes after `BUS` has gone false: read before it, it never hides a loss.
static USB_LOSSES: AtomicU32 = AtomicU32::new(0);
static PLAYING: AtomicBool = AtomicBool::new(false);
static VOLUME: AtomicI16 = AtomicI16::new(volume::DEFAULT);
static MUTE: AtomicBool = AtomicBool::new(false);
/// Ends of a stream, which leave no underrun behind them.
static STREAM_STOPS: AtomicU32 = AtomicU32::new(0);
static AMP_STATE: AtomicU8 = AtomicU8::new(AMP_OFF);
static CORE1_BEAT: AtomicU32 = AtomicU32::new(0);
static AMP_BEAT: AtomicU32 = AtomicU32::new(0);
/// Coalesces every change of the state above into one wake of the amplifier task.
static WAKE: Signal<CriticalSectionRawMutex, ()> = Signal::new();
/// Alternate setting of the streaming interface, which selects the sample format.
static STREAM_ALT: AtomicU8 = AtomicU8::new(0);
static ALT_CHANGED: Signal<CriticalSectionRawMutex, ()> = Signal::new();

/// What the amplifier task last read, for the status line.
static AMP_VIEW: Mutex<CriticalSectionRawMutex, Cell<AmpView>> =
    Mutex::new(Cell::new(AmpView::new()));
/// Bounded so that a port nobody reads never holds the amplifier task: a note that finds it
/// full is dropped and counted.
static NOTES: Channel<CriticalSectionRawMutex, Note, 16> = Channel::new();
static REQUEST: Signal<CriticalSectionRawMutex, Command> = Signal::new();
static ANSWERED: Signal<CriticalSectionRawMutex, ()> = Signal::new();
static RESTART: AtomicBool = AtomicBool::new(false);
/// The restart answer is out, or has nowhere to go.
static RESTART_ANSWERED: Signal<CriticalSectionRawMutex, ()> = Signal::new();
// Counters below are written only by tasks of the core 0 executor, never by an interrupt, so
// a load then a store cannot lose a step (thumbv6m has no atomic read-modify-write).
static DROPPED: AtomicU32 = AtomicU32::new(0);
static I2C_FAILED: AtomicU32 = AtomicU32::new(0);
static I2C_RECOVERIES: AtomicU32 = AtomicU32::new(0);
static CHECK_FAILS: AtomicU8 = AtomicU8::new(0);
/// Low until it is read: high says that the amplifier has its supply.
static ERROR_LOW: AtomicBool = AtomicBool::new(true);
/// An amplifier answers behind a low error line, which is then not wired.
static LINE_UNUSED: AtomicBool = AtomicBool::new(false);
static ERROR_FALLS: AtomicU32 = AtomicU32::new(0);
static ERROR_FELL: Signal<CriticalSectionRawMutex, ()> = Signal::new();
/// A low error line cuts the amplifier now, rather than being tolerated while its PLL settles.
static LINE_CUTS: AtomicBool = AtomicBool::new(false);

const AMP_OFF: u8 = 0;
const AMP_FAULT: u8 = 1;
const AMP_OK: u8 = 2;
const AMP_MISSING: u8 = 3;

// Watchdog registers, written raw by the panic handler, which cannot borrow the driver.
const WATCHDOG_SCRATCH0: *mut u32 = 0x4005_800C as *mut u32;
const WATCHDOG_CTRL_SET: *mut u32 = 0x4005_A000 as *mut u32;
const WATCHDOG_TRIGGER: u32 = 1 << 31;
/// Scratch 1 holds this while the firmware runs with the watchdog armed. The bootrom and
/// the flashing tools also reboot through the watchdog, and their resets must not count.
const ARMED_SCRATCH: usize = 1;
const ARMED_MAGIC: u32 = 0x4d45_4c4f;
/// Failed runs in a row, cleared once USB is configured. The bootrom uses scratch 4 to 7, and
/// 0 and 1 on the way to its bootloader, which clears the armed mark.
const STARTS_SCRATCH: usize = 2;

#[embassy_executor::main]
async fn main(spawner: Spawner) {
    let p = embassy_rp::init(Default::default());
    let mut watchdog = Watchdog::new(p.WATCHDOG);
    leave_failing_firmware(&mut watchdog);
    let panics = panic_count(&mut watchdog);
    // A core halted by a debug probe would otherwise reset the chip under the debugger.
    watchdog.pause_on_debug(true);
    watchdog.start(WATCHDOG_TIMEOUT);
    watchdog.set_scratch(ARMED_SCRATCH, ARMED_MAGIC);
    let sys_hz = clocks::clk_sys_freq();
    FEEDBACK.store(feedback::seed(sys_hz, DEFAULT_RATE), Ordering::Relaxed);

    // GP8 is high to enable: a transistor inverts it into /ENABLE. Never wire GP8 straight to
    // pin 8 of the AMP-PRO V3.2, which is pulled up to 4.2 V.
    // See `docs/hardware/audio.md`, "USB to I2S bridge".
    let booster = Output::new(p.PIN_11, Level::Low);
    let enable = Output::new(p.PIN_8, Level::Low);
    let mute = Output::new(p.PIN_9, Level::Low);
    // The mute of an Amp4, also low to mute. It goes nowhere on the other boards.
    let mut amp4_mute = Output::new(p.PIN_12, Level::Low);
    // The series resistor and the pull-down of this line divide its high: at the 2 mA that
    // `Output::new` leaves, too little of it is left on the pin of the amp.
    amp4_mute.set_drive_strength(Drive::_12mA);
    // Pulled down: only the pull-up of a supplied amplifier raises it, and the bridge feeds
    // nothing into one that has no supply.
    let error = Input::new(p.PIN_10, Pull::Down);
    let controls = PanelPins {
        a: Input::new(p.PIN_14, Pull::Up),
        b: Input::new(p.PIN_15, Pull::Up),
        push: Input::new(p.PIN_26, Pull::Up),
        snooze: Input::new(p.PIN_27, Pull::Up),
        standby: Input::new(p.PIN_28, Pull::Up),
    };

    let Pio {
        mut common,
        mut sm0,
        ..
    } = Pio::new(p.PIO0, Irqs);
    let clocks = i2s::start(
        &mut common,
        &mut sm0,
        p.PIN_1,
        p.PIN_2,
        p.PIN_3,
        sys_hz,
        DEFAULT_RATE,
        || Drive::_4mA,
    );
    let lines = AmpLines {
        booster,
        enable,
        mute,
        amp4_mute,
        mute_pin: MutePin::new(),
        clocks,
        state: Lines::SAFE,
    };
    let i2s = sm0;
    static CORE1_STACK: StaticCell<Stack<4096>> = StaticCell::new();
    spawn_core1(p.CORE1, CORE1_STACK.init(Stack::new()), move || {
        feed_i2s(i2s)
    });

    let i2c = Bus::new(p.I2C1, p.PIN_7, p.PIN_6);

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
    config.serial_number = Some(firmware_version());
    config.max_power = 100;
    // Three functions: each one gets an interface association, which needs these codes.
    config.composite_with_iads = true;
    config.device_class = 0xEF;
    config.device_sub_class = 0x02;
    config.device_protocol = 0x01;

    // 279 bytes used. embassy-usb panics here, at each start, when the descriptors do not fit.
    static CONFIG_DESC: StaticCell<[u8; 384]> = StaticCell::new();
    static BOS_DESC: StaticCell<[u8; 32]> = StaticCell::new();
    static CONTROL_BUF: StaticCell<[u8; CONTROL_BYTES]> = StaticCell::new();
    static HANDLER: StaticCell<UacHandler> = StaticCell::new();
    static CDC_STATE: StaticCell<cdc_acm::State> = StaticCell::new();
    static HID_STATE: StaticCell<usb_hid::State> = StaticCell::new();
    let mut builder = Builder::new(
        driver,
        config,
        CONFIG_DESC.init([0; 384]),
        BOS_DESC.init([0; 32]),
        &mut [],
        CONTROL_BUF.init([0; CONTROL_BYTES]),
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

    // After the audio function, so the stream keeps endpoints 0x01 and 0x81. Its handler is
    // registered before the audio one, which refuses every class request it does not know.
    let serial = CdcAcmClass::new(
        &mut builder,
        CDC_STATE.init(cdc_acm::State::new()),
        SERIAL_PACKET as u16,
    );
    let (serial_tx, serial_rx, serial_control) = serial.split_with_control();

    // Before the audio handler, for the same reason as the serial port.
    let reports = PanelReports::new(
        &mut builder,
        HID_STATE.init(usb_hid::State::new()),
        usb_hid::Config {
            report_descriptor: &REPORT_DESCRIPTOR,
            request_handler: None,
            poll_ms: hid::POLL_MS,
            max_packet_size: REPORT_LEN as u16,
            hid_subclass: HidSubclass::No,
            hid_boot_protocol: HidBootProtocol::None,
        },
    );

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
    spawner.spawn(watch_error(error).unwrap());
    spawner.spawn(front_panel(controls, reports).unwrap());
    spawner.spawn(led(ws, board_led, panics).unwrap());
    spawner.spawn(serial_lines(serial_tx, panics).unwrap());
    spawner.spawn(serial_commands(serial_rx, serial_control).unwrap());
    spawner.spawn(feed_watchdog(watchdog).unwrap());
    amplifier(i2c, lines, sys_hz).await;
}

/// Read from the marked text, so that the linker keeps it in the file.
fn firmware_version() -> &'static str {
    version::unmarked(core::hint::black_box(&VERSION_MARK))
}

/// Comes before `panic_count`, which forgets how the last run ended, and before the first pin
/// is driven: in the bootloader the resistors of the bridge board hold the amplifier.
fn leave_failing_firmware(watchdog: &mut Watchdog) {
    let failed =
        watchdog.get_scratch(ARMED_SCRATCH) == ARMED_MAGIC && watchdog.reset_reason().is_some();
    let starts = start::failed_starts(watchdog.get_scratch(STARTS_SCRATCH), failed);
    watchdog.set_scratch(STARTS_SCRATCH, starts);
    if start::gives_up(starts) {
        embassy_rp::rom_data::reset_to_usb_boot(0, 0);
    }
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

/// Busy-polls the TX FIFO on core 1, which has nothing else to do. Silence goes out
/// whenever the ring is not running, so the PIO never stops clocking: a pause does not unlock
/// the amplifier. Its pins may still be held low downstream, by the clock line.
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
        bump(&STREAM_STOPS);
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
    if !active {
        let losses = USB_LOSSES.load(Ordering::Relaxed);
        USB_LOSSES.store(losses.wrapping_add(1), Ordering::Release);
    }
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
    booster: Output<'static>,
    enable: Output<'static>,
    mute: Output<'static>,
    amp4_mute: Output<'static>,
    mute_pin: MutePin,
    clocks: i2s::Gate,
    state: Lines,
}

impl AmpLines {
    fn set(&mut self, line: Line, on: bool) {
        self.state.set(line, on);
        match line {
            Line::Booster => self.booster.set_level(on.into()),
            Line::Enable => self.enable.set_level(on.into()),
            // /MUTE itself: low is muted.
            Line::Mute => {
                self.mute.set_level((!on).into());
                self.mute_pin.rule(on);
                self.drive_amp4_mute();
            }
            Line::Clocks => self.clocks.set(on),
        }
    }

    fn drive_amp4_mute(&mut self) {
        self.amp4_mute.set_level((!self.mute_pin.is_low()).into());
    }

    fn start_mute_test(&mut self, usb_losses: u32) -> bool {
        let started = self.mute_pin.start(now_ms(), usb_losses);
        self.drive_amp4_mute();
        started
    }

    /// Returns whether a test has ended since the last call.
    fn update_mute_test(&mut self, bus: bool, usb_losses: u32) -> bool {
        let over = self.mute_pin.update(now_ms(), bus, usb_losses);
        self.drive_amp4_mute();
        over
    }

    /// Silences the amplifier without I2C, which may be what failed.
    fn safe(&mut self) {
        self.set(Line::Mute, true);
        self.set(Line::Enable, false);
        self.set(Line::Clocks, false);
    }
}

/// The edge is latched by the hardware, so a pulse shorter than the interrupt latency still
/// counts. One that falls just before the wait is armed is lost: reading the level again
/// catches it when the line stays low.
#[embassy_executor::task]
async fn watch_error(mut error: Input<'static>) -> ! {
    let mut was_low = true;
    loop {
        let edge = with_timeout(ERROR_POLL, error.wait_for_falling_edge())
            .await
            .is_ok();
        let low = error.is_low();
        ERROR_LOW.store(low, Ordering::Relaxed);
        if edge || (low && !was_low) {
            bump(&ERROR_FALLS);
            ERROR_FELL.signal(());
            Timer::after(ERROR_HOLDOFF).await;
        }
        was_low = low;
    }
}

struct PanelPins {
    a: Input<'static>,
    b: Input<'static>,
    push: Input<'static>,
    snooze: Input<'static>,
    standby: Input<'static>,
}

impl PanelPins {
    /// Each contact closes to GND.
    fn read(&self) -> Contacts {
        Contacts {
            a: self.a.is_low(),
            b: self.b.is_low(),
            push: self.push.is_low(),
            snooze: self.snooze.is_low(),
            standby: self.standby.is_low(),
        }
    }
}

type PanelReports = HidWriter<'static, Driver<'static, USB>, REPORT_LEN>;

/// Knows nothing of the amplifier: the controls answer whatever its state.
#[embassy_executor::task]
async fn front_panel(pins: PanelPins, mut reports: PanelReports) -> ! {
    let mut panel = Panel::new();
    loop {
        // First, so the pull-ups have raised the lines. Not a ticker, which takes its late
        // samples at once after a stall: a bounce would then count as a held level.
        Timer::after_micros(SAMPLE_US).await;
        if panel.sample(pins.read(), BUS.load(Ordering::Relaxed)) {
            // Never waits: the write is done in one poll, or not at all while the host has yet
            // to read the previous report.
            panel.offer(|report| poll_once(reports.write(report)).is_ready());
        }
    }
}

/// Returns when the error line falls and must cut the amplifier during `action`. A fall that
/// must not is left in `fell`, and shortens a wait.
async fn error_cut(sup: &Supervisor, action: Action, fell: &mut bool) {
    loop {
        ERROR_FELL.wait().await;
        if sup.cuts(action, now_ms()) {
            return;
        }
        *fell = true;
        WAKE.signal(());
    }
}

fn bump(counter: &AtomicU32) {
    counter.store(
        counter.load(Ordering::Relaxed).wrapping_add(1),
        Ordering::Relaxed,
    );
}

fn count<T, E>((result, trace): (Result<T, E>, Trace)) -> Option<T> {
    if result.is_err() {
        bump(&I2C_FAILED);
    }
    for _ in trace.iter().filter(|f| f.recovery.is_some()) {
        bump(&I2C_RECOVERIES);
    }
    result.ok()
}

async fn write(i2c: &mut Bus, addr: u8, reg: u8, val: u8) -> bool {
    count(i2c.write_reg(addr, reg, val).await).is_some()
}

async fn read(i2c: &mut Bus, addr: u8, reg: u8) -> Option<u8> {
    count(i2c.read_reg(addr, reg).await)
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

/// Looks for an amplifier behind a low error line. Not counted as I2C failures: nothing
/// answers for as long as there is no supply.
async fn detect(i2c: &mut Bus) -> Outcome {
    for (_, addr) in amp::PROBE {
        if i2c.read_reg(addr, 0).await.0.is_ok() {
            return Outcome::Done;
        }
    }
    Outcome::Failed
}

/// The bus of a check: the status line shows what the last one read, so nothing else records.
struct CheckBus<'a> {
    bus: &'a mut Bus,
    addr: u8,
    readings: &'a mut Readings,
}

impl control::ErrorBus for CheckBus<'_> {
    async fn read_reg(&mut self, reg: u8) -> Option<u8> {
        let v = read(self.bus, self.addr, reg).await;
        self.readings.record(reg, v);
        v
    }

    async fn pause_ms(&mut self, ms: u32) {
        Timer::after_millis(ms.into()).await;
    }
}

struct CommandBus<'a> {
    bus: &'a mut Bus,
    addr: u8,
}

impl control::ErrorBus for CommandBus<'_> {
    async fn read_reg(&mut self, reg: u8) -> Option<u8> {
        read(self.bus, self.addr, reg).await
    }

    async fn pause_ms(&mut self, ms: u32) {
        Timer::after_millis(ms.into()).await;
    }
}

impl control::RegisterBus for CommandBus<'_> {
    async fn write_reg(&mut self, reg: u8, val: u8) -> bool {
        write(self.bus, self.addr, reg, val).await
    }

    fn now_ms(&self) -> u64 {
        now_ms()
    }

    fn stream(&self) -> Option<Stream> {
        let on = PLAYING.load(Ordering::Relaxed) && RING.is_running();
        on.then(|| Stream {
            rate: REQ_RATE.load(Ordering::Relaxed),
            breaks: STREAM_STOPS
                .load(Ordering::Relaxed)
                .wrapping_add(RING.underruns()),
        })
    }
}

async fn check(
    i2c: &mut Bus,
    readings: &mut Readings,
    amp: Amp,
    addr: u8,
    vol: i16,
    mute: bool,
) -> Outcome {
    let expected = amp.expected(vol, mute);
    readings.start(amp.error_register(), expected.as_slice());
    control::check(
        &mut CheckBus {
            bus: i2c,
            addr,
            readings,
        },
        amp.error_register(),
        expected.as_slice(),
    )
    .await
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
                    && run(i2c, addr, lines, amp.registers(vol, true)).await == Outcome::Failed
                {
                    lines.safe();
                    outcome = Outcome::Failed;
                }
            }
            Step::HoldMute => lines.set(Line::Mute, true),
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
                // already safe if the mute failed, and a later pass runs the change again.
                if taken.is_err() {
                    return control::not_applied(outcome);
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
/// that it stays there. A check makes at most 2 x (1 + registers) transfers of about 42 ms
/// each, plus the `CONFIRM_MS` pauses: about 0.43 s for the MA12070P, 0.5 s for the TAS5756M,
/// under the 0.9 s the heartbeat allows. A register added is weighed against the watchdog.
/// The supply sequences run one step per pass, for the same reason.
async fn amplifier(mut i2c: Bus, mut lines: AmpLines, sys_hz: u32) -> ! {
    let mut sup = Supervisor::new(DEFAULT_RATE);
    let mut found: Option<(Amp, u8)> = None;
    let mut diag = Diag::new();
    loop {
        AMP_BEAT.store(
            AMP_BEAT.load(Ordering::Relaxed).wrapping_add(1),
            Ordering::Relaxed,
        );
        let usb_losses = USB_LOSSES.load(Ordering::Acquire);
        let w = Wanted {
            bus: BUS.load(Ordering::Relaxed),
            playing: PLAYING.load(Ordering::Relaxed),
            volume: VOLUME.load(Ordering::Relaxed),
            mute: MUTE.load(Ordering::Relaxed),
            rate: REQ_RATE.load(Ordering::Relaxed),
            error_low: ERROR_LOW.load(Ordering::Relaxed),
            restart: RESTART.load(Ordering::Relaxed),
        };
        let action = sup.next(&w, now_ms());
        LINE_CUTS.store(sup.cuts(Action::Cut, now_ms()), Ordering::Relaxed);
        LINE_UNUSED.store(sup.line_unused(), Ordering::Relaxed);
        let mut fell = false;
        let work = async {
            match (action, found) {
                (Action::Wait(ms), _) => {
                    let powered = found.filter(|_| sup.powered());
                    if !diag.serve(&mut i2c, &mut lines, powered, usb_losses).await {
                        select(WAKE.wait(), Timer::after_millis(ms.into())).await;
                    }
                    Outcome::Done
                }
                (Action::Cut, _) => Outcome::ErrorLine,
                (Action::Start { .. } | Action::Stop { .. }, _) => {
                    match action.op() {
                        Some(Op::Set(line, on)) => lines.set(line, on),
                        Some(Op::DelayMs(ms)) => Timer::after_millis(ms.into()).await,
                        Some(Op::Write(..)) | None => {}
                    }
                    Outcome::Done
                }
                (Action::Retime { rate }, _) => {
                    let powered = found.filter(|_| sup.powered());
                    retime(&mut i2c, powered, &mut lines, sys_hz, rate, w.volume).await
                }
                (Action::Detect, _) => detect(&mut i2c).await,
                (Action::Probe, _) => {
                    found = probe(&mut i2c).await;
                    if found.is_some() {
                        Outcome::Done
                    } else {
                        Outcome::Failed
                    }
                }
                (Action::Restart, _) => {
                    // No activity LED; both the drive and PICOBOOT stay enabled.
                    embassy_rp::rom_data::reset_to_usb_boot(0, 0);
                    Outcome::Done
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
                (
                    Action::Check { volume, mute } | Action::LineCheck { volume, mute },
                    Some((amp, addr)),
                ) => check(&mut i2c, &mut diag.view.readings, amp, addr, volume, mute).await,
            }
        };
        // The line comes first: an edge already there leaves no transfer to the work.
        let outcome = match select(error_cut(&sup, action, &mut fell), work).await {
            Either::First(()) => Outcome::ErrorLine,
            Either::Second(outcome) => outcome,
        };
        let safe = sup.report(action, outcome, now_ms());
        if safe {
            lines.safe();
        }
        if fell {
            sup.error_fell();
        }
        if !sup.powered() {
            diag.unpowered(outcome);
        }
        if lines.update_mute_test(w.bus, usb_losses) {
            post(Note::MuteTestOver);
        }
        diag.view.amp = found;
        diag.view.lines = lines.state;
        diag.view.mute_test = lines.mute_pin.testing();
        CHECK_FAILS.store(sup.check_fails(), Ordering::Relaxed);
        AMP_VIEW.lock(|v| v.set(diag.view));
        if let Some(e) = diag.tracker.on(action, outcome, safe) {
            post(Note::Event(e));
        }
        let state = match sup.state() {
            AmpState::Off => AMP_OFF,
            AmpState::Missing => AMP_MISSING,
            AmpState::Fault => AMP_FAULT,
            AmpState::Ok => AMP_OK,
        };
        AMP_STATE.store(state, Ordering::Relaxed);
    }
}

#[embassy_executor::task]
async fn led(
    mut ws: PioWs2812<'static, PIO1, 0, 1, LedOrder>,
    mut board_led: Output<'static>,
    panics: u32,
) -> ! {
    let mut ind = Indicator::new(RING.underruns(), RING.overruns());
    let mut shown = None;
    let mut tick = Ticker::every(Duration::from_millis(indicator::TICK_MS.into()));
    loop {
        let show = ind.step(&status(panics));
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

fn reported_amp() -> AmpState {
    match AMP_STATE.load(Ordering::Relaxed) {
        AMP_OFF => AmpState::Off,
        AMP_MISSING => AmpState::Missing,
        AMP_OK => AmpState::Ok,
        _ => AmpState::Fault,
    }
}

fn status(panics: u32) -> Status {
    let line_fault = ERROR_LOW.load(Ordering::Relaxed) && LINE_CUTS.load(Ordering::Relaxed);
    Status {
        usb: BUS.load(Ordering::Relaxed),
        playing: RING.is_running(),
        amp: indicator::amp_state(reported_amp(), line_fault),
        panics,
        underruns: RING.underruns(),
        overruns: RING.overruns(),
    }
}

fn post(note: Note) {
    if NOTES.try_send(note).is_err() {
        bump(&DROPPED);
    }
}

/// The amplifier task's side of the serial port. Each call of `serve` does one bounded piece
/// of I2C work, so the heartbeat still advances between two pieces.
struct Diag {
    view: AmpView,
    tracker: Tracker,
    dump: Option<Dump>,
    /// A command was taken and the serial port waits for its answer.
    asked: bool,
    next_accumulator: u64,
    unrestored: Unrestored,
}

impl Diag {
    fn new() -> Diag {
        Diag {
            view: AmpView::new(),
            tracker: Tracker::new(),
            dump: None,
            asked: false,
            next_accumulator: 0,
            unrestored: Unrestored::new(),
        }
    }

    /// The last note of a request also lets the serial port take the next command.
    fn answer(&mut self, note: Note) {
        self.asked = false;
        post(note);
        ANSWERED.signal(());
    }

    /// The registers are lost, and with them what the commands in progress wanted from them.
    fn unpowered(&mut self, outcome: Outcome) {
        self.unrestored = Unrestored::new();
        self.view.accumulator = Read::Unread;
        self.dump = None;
        if self.asked {
            self.answer(Note::Refused(if outcome == Outcome::ErrorLine {
                Refusal::Cut
            } else {
                Refusal::NotPowered
            }));
        }
    }

    /// May be dropped at any wait, by a fall of the error line; `unpowered` then follows.
    /// Returns whether to come back without a wait.
    async fn serve(
        &mut self,
        i2c: &mut Bus,
        lines: &mut AmpLines,
        powered: Option<(Amp, u8)>,
        usb_losses: u32,
    ) -> bool {
        // Ahead of the commands: a test would take the values it left for the original ones.
        if let Some((_, addr)) = powered
            && !self.unrestored.is_empty()
        {
            let mut bus = CommandBus { bus: i2c, addr };
            self.unrestored.restore(&mut bus).await;
            return false;
        }
        if let Some(cmd) = REQUEST.try_take() {
            self.asked = true;
            match (cmd, powered) {
                // Taken by the serial task, which never sends it here.
                (Command::Bootsel, _) => {}
                (_, None) => self.answer(Note::Refused(Refusal::NotPowered)),
                (Command::Dump, Some((amp, _))) => {
                    self.dump = Some(Dump::new(amp.dump_registers()));
                }
                (Command::Clear, Some((amp, addr))) => {
                    let mut bus = CommandBus { bus: i2c, addr };
                    let note = command::clear(&mut bus, amp).await;
                    if let Note::Clear(Clear::Done(after)) = note {
                        self.view.accumulator = after;
                    }
                    self.answer(note);
                    return true;
                }
                (Command::DataTest, Some((amp, addr))) => {
                    let mut bus = CommandBus { bus: i2c, addr };
                    let note = command::data_test(&mut bus, amp, &mut self.unrestored).await;
                    self.answer(note);
                    return true;
                }
                (Command::MuteTest, Some((amp, _))) => {
                    self.answer(if !amp.has_mute_pin() {
                        Note::Refused(Refusal::NoMutePin)
                    } else if lines.start_mute_test(usb_losses) {
                        Note::MuteTestStarted
                    } else {
                        Note::Refused(Refusal::AlreadyMuted)
                    });
                    return true;
                }
            }
        }
        let Some((amp, addr)) = powered else {
            return false;
        };
        // A dump note waits for room rather than being dropped.
        if let Some(dump) = &mut self.dump
            && NOTES.free_capacity() > 0
        {
            let regs = dump.chunk();
            let mut values = [None; diag::DUMP_CHUNK];
            for (v, &reg) in values.iter_mut().zip(regs) {
                *v = read(i2c, addr, reg).await;
            }
            let note = dump.note(&values[..regs.len()]);
            if dump.chunk().is_empty() {
                self.dump = None;
                self.answer(note);
            } else {
                post(note);
            }
            return true;
        }
        if let Some(reg) = amp.accumulator()
            && now_ms() >= self.next_accumulator
        {
            self.next_accumulator = now_ms() + ACCUMULATOR_MS;
            let mut bus = CommandBus { bus: i2c, addr };
            self.view.accumulator = control::read_errors(&mut bus, reg).await.into();
            return true;
        }
        false
    }
}

fn view(panics: u32) -> View {
    let rate = APPLIED_RATE.load(Ordering::Relaxed);
    View {
        uptime_ms: now_ms(),
        amp: AMP_VIEW.lock(Cell::get),
        reported: reported_amp(),
        error_line_low: (!LINE_UNUSED.load(Ordering::Relaxed))
            .then(|| ERROR_LOW.load(Ordering::Relaxed)),
        led: status(panics),
        rate,
        format: SampleFormat::from_alt_setting(STREAM_ALT.load(Ordering::Relaxed)),
        volume: VOLUME.load(Ordering::Relaxed),
        mute: MUTE.load(Ordering::Relaxed),
        i2c_failed: I2C_FAILED.load(Ordering::Relaxed),
        recoveries: I2C_RECOVERIES.load(Ordering::Relaxed),
        check_fails: CHECK_FAILS.load(Ordering::Relaxed),
        dropped: DROPPED.load(Ordering::Relaxed),
        version: firmware_version(),
        error_falls: ERROR_FALLS.load(Ordering::Relaxed),
    }
}

/// A status line a second and every note, while the host holds DTR. Without DTR, or when a
/// packet times out, the text is dropped and counted: nothing here waits on the host for
/// long, and nothing else waits on this task.
#[embassy_executor::task]
async fn serial_lines(mut tx: Sender<'static, Driver<'static, USB>>, panics: u32) -> ! {
    let mut text = Buf::<{ diag::TEXT_BYTES }>::new();
    let mut next = Instant::now() + LINE_PERIOD;
    let mut cut = false;
    loop {
        let note = match select(Timer::at(next), NOTES.receive()).await {
            Either::First(()) => {
                next = Instant::now() + LINE_PERIOD;
                None
            }
            Either::Second(n) => Some(n),
        };
        let restarting = matches!(note, Some(Note::Restarting));
        if !tx.dtr() {
            if restarting {
                RESTART_ANSWERED.signal(());
            }
            continue;
        }
        text.clear();
        // A line cut by a stalled host must not run into the next one.
        if cut {
            let _ = text.write_str("\n");
        }
        let v = view(panics);
        let _ = match &note {
            Some(Note::Event(e)) => diag::write_line(&v, Some(*e), &mut text),
            Some(n) => diag::write_note(n, &mut text),
            None => diag::write_line(&v, None, &mut text),
        };
        cut = !send(&mut tx, text.as_bytes()).await;
        if cut {
            bump(&DROPPED);
        }
        if restarting {
            RESTART_ANSWERED.signal(());
        }
    }
}

async fn send(tx: &mut Sender<'static, Driver<'static, USB>>, data: &[u8]) -> bool {
    for chunk in data.chunks(SERIAL_PACKET) {
        if !matches!(
            with_timeout(SERIAL_WRITE_TIMEOUT, tx.write_packet(chunk)).await,
            Ok(Ok(()))
        ) {
            return false;
        }
    }
    if data.len().is_multiple_of(SERIAL_PACKET) {
        let _ = with_timeout(SERIAL_WRITE_TIMEOUT, tx.write_packet(&[])).await;
    }
    true
}

/// One command at a time: the next is read once the amplifier task has answered.
#[embassy_executor::task]
async fn serial_commands(
    mut rx: Receiver<'static, Driver<'static, USB>>,
    control: ControlChanged<'static>,
) -> ! {
    let mut reader = CommandReader::new();
    let mut buf = [0u8; SERIAL_PACKET];
    loop {
        rx.wait_connection().await;
        // A partial command does not survive the port closing, which the endpoint does not
        // report. Any change counts, as a close and reopen during an answer shows DTR up
        // again; it comes first, ahead of the bytes of the new opening.
        let n = loop {
            match select(control.control_changed(), rx.read_packet(&mut buf)).await {
                Either::First(()) => reader = CommandReader::new(),
                Either::Second(Ok(n)) => break n,
                Either::Second(Err(_)) => {
                    reader = CommandReader::new();
                    break 0;
                }
            }
        };
        for &b in &buf[..n] {
            match reader.push(b) {
                None => {}
                Some(Err(refusal)) => post(Note::Refused(refusal)),
                Some(Ok(Command::Bootsel)) => {
                    // A host that does not read must not hold the restart back.
                    let _ = with_timeout(SERIAL_WRITE_TIMEOUT, async {
                        NOTES.send(Note::Restarting).await;
                        RESTART_ANSWERED.wait().await;
                    })
                    .await;
                    RESTART.store(true, Ordering::Relaxed);
                    WAKE.signal(());
                    core::future::pending::<()>().await;
                }
                Some(Ok(cmd)) => {
                    ANSWERED.reset();
                    REQUEST.signal(cmd);
                    WAKE.signal(());
                    ANSWERED.wait().await;
                }
            }
        }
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
        if CONFIGURED.load(Ordering::Relaxed) {
            watchdog.set_scratch(STARTS_SCRATCH, 0);
        }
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
    // writes scratch 0 after boot, except the restart in BOOTSEL, which does not return,
    // and the trigger resets the whole chip.
    unsafe {
        let n = WATCHDOG_SCRATCH0.read_volatile();
        WATCHDOG_SCRATCH0.write_volatile(n.wrapping_add(1));
        WATCHDOG_CTRL_SET.write_volatile(WATCHDOG_TRIGGER);
    }
    // Before the watchdog is started the trigger may not reset: fall back on the core.
    cortex_m::peripheral::SCB::sys_reset()
}
