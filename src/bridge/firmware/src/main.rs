//! USB Audio Class 1 speaker that plays to an I2S amplifier, for an RP2040 board.
//!
//! Core 1 feeds the I2S state machine from the frame ring and never waits on anything
//! else. Core 0 runs USB, the stream and feedback endpoints, the amplifier and the LED.
//! Wiring and amplifier facts: docs/hardware/audio.md.

#![no_std]
#![no_main]

use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};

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
use embassy_rp::{Peri, bind_interrupts, clocks, dma, pio};
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_sync::channel::Channel;
use embassy_time::{Duration, Ticker, Timer};
use embassy_usb::control::{InResponse, OutResponse, Recipient, Request, RequestType};
use embassy_usb::descriptor::{SynchronizationType, UsageType};
use embassy_usb::driver::{Endpoint as _, EndpointError, EndpointIn, EndpointOut, EndpointType};
use embassy_usb::{Builder, Handler};
use fixed::FixedU32;
use melosik_bridge_core::amp::{self, Amp, Line, Op};
use melosik_bridge_core::feedback::{self, Feedback};
use melosik_bridge_core::format::{self, DEFAULT_RATE, SampleFormat};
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

static RING: Ring<RING_FRAMES> = Ring::new();
/// Rate the host selected; core 1 retimes the I2S clock when it changes.
static RATE: AtomicU32 = AtomicU32::new(DEFAULT_RATE);
static FEEDBACK: AtomicU32 = AtomicU32::new(0);
static USB_ACTIVE: AtomicBool = AtomicBool::new(false);
static AMP_FOUND: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Copy)]
enum Event {
    Control(Change),
    Streaming(bool),
    Bus(bool),
}

static EVENTS: Channel<CriticalSectionRawMutex, Event, 8> = Channel::new();

fn send(e: Event) {
    // A full queue only drops an event the host repeats (volume) or that the stream
    // tasks resend; the control endpoint must never block.
    let _ = EVENTS.try_send(e);
}

#[embassy_executor::main]
async fn main(spawner: Spawner) {
    let p = embassy_rp::init(Default::default());
    let sys_hz = clocks::clk_sys_freq();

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
        feed_i2s(i2s, sys_hz)
    });

    let mut i2c_cfg = i2c::Config::default();
    i2c_cfg.frequency = 100_000;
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
    streaming.alt_setting(uac::CLASS_AUDIO, uac::SUBCLASS_AUDIOSTREAMING, 0, None);
    // Each format gets its own endpoints: the stack disables an endpoint shared by two
    // alternate settings when the host moves from one to the other.
    let mut data_endpoints = [0u8; 2];
    let mut stream_eps = [None, None];
    for (i, fmt) in SampleFormat::ALL.into_iter().enumerate() {
        let mut alt =
            streaming.alt_setting(uac::CLASS_AUDIO, uac::SUBCLASS_AUDIOSTREAMING, 0, None);
        alt.descriptor(uac::CS_INTERFACE, &uac::AS_GENERAL);
        alt.descriptor(uac::CS_INTERFACE, &uac::format_type(fmt));
        let data =
            alt.alloc_endpoint_out(EndpointType::Isochronous, None, fmt.max_packet_size(), 1);
        let fb = alt.alloc_endpoint_in(
            EndpointType::Isochronous,
            None,
            uac::FEEDBACK_PACKET_SIZE,
            1,
        );
        alt.endpoint_descriptor(
            data.info(),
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
        data_endpoints[i] = data.info().addr.into();
        stream_eps[i] = Some((fmt, data, fb));
    }
    drop(func);

    let handler = HANDLER.init(UacHandler {
        controls: Controls::new(control_interface, data_endpoints, DEFAULT_RATE),
    });
    builder.handler(handler);
    let usb = builder.build();

    spawner.spawn(run_usb(usb).unwrap());
    for (fmt, data, fb) in stream_eps.into_iter().flatten() {
        spawner.spawn(stream(data, fmt, sys_hz).unwrap());
        spawner.spawn(send_feedback(fb).unwrap());
    }
    spawner.spawn(led(ws, board_led, error).unwrap());
    amplifier(i2c, enable, mute).await;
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
fn feed_i2s(mut sm: StateMachine<'static, PIO0, 0>, sys_hz: u32) -> ! {
    let mut rate = DEFAULT_RATE;
    loop {
        let want = RATE.load(Ordering::Relaxed);
        if want != rate {
            rate = want;
            sm.set_clock_divider(FixedU32::from_bits(format::pio_divider_q8(sys_hz, rate)));
            sm.clkdiv_restart();
        }
        let [l, r] = RING.pop().unwrap_or([0, 0]);
        while !sm.tx().try_push(l) {}
        while !sm.tx().try_push(r) {}
    }
}

type UsbDevice = embassy_usb::UsbDevice<'static, Driver<'static, USB>>;

#[embassy_executor::task]
async fn run_usb(mut usb: UsbDevice) -> ! {
    usb.run().await
}

#[embassy_executor::task(pool_size = 2)]
async fn stream(mut ep: Endpoint<'static, USB, Out>, fmt: SampleFormat, sys_hz: u32) -> ! {
    let mut buf = [0u8; 300];
    loop {
        ep.wait_enabled().await;
        send(Event::Streaming(true));
        let mut rate = 0;
        let mut target = 0;
        let mut fb = Feedback::new(0, 0);
        loop {
            let n = match ep.read(&mut buf).await {
                Ok(n) => n,
                Err(EndpointError::BufferOverflow) => continue,
                Err(EndpointError::Disabled) => break,
            };
            let want = RATE.load(Ordering::Relaxed);
            if want != rate {
                rate = want;
                target = target_frames(rate);
                let mhz = format::actual_rate_mhz(sys_hz, format::pio_divider_q8(sys_hz, rate));
                fb = Feedback::new(mhz, target);
            }
            fmt.unpack(&buf[..n], |f| {
                RING.push(f);
            });
            RING.start_when_primed(target as usize);
            FEEDBACK.store(fb.update(RING.level() as u32), Ordering::Relaxed);
        }
        RING.request_flush();
        send(Event::Streaming(false));
    }
}

#[embassy_executor::task(pool_size = 2)]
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
}

impl Handler for UacHandler {
    fn configured(&mut self, configured: bool) {
        USB_ACTIVE.store(configured, Ordering::Relaxed);
        send(Event::Bus(configured));
    }

    fn suspended(&mut self, suspended: bool) {
        let active = !suspended && USB_ACTIVE.load(Ordering::Relaxed);
        send(Event::Bus(active));
    }

    fn reset(&mut self) {
        USB_ACTIVE.store(false, Ordering::Relaxed);
        send(Event::Bus(false));
    }

    fn control_out(&mut self, req: Request, data: &[u8]) -> Option<OutResponse> {
        let setup = Self::setup(&req)?;
        match self.controls.control_out(&setup, data) {
            None => Some(OutResponse::Rejected),
            Some(change) => {
                if let Some(c) = change {
                    if let Change::Rate(r) = c {
                        RATE.store(r, Ordering::Relaxed);
                    }
                    send(Event::Control(c));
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

async fn run(
    i2c: &mut I2c<'static, I2C1, i2c::Async>,
    addr: u8,
    lines: &mut AmpLines,
    ops: &[Op],
) -> bool {
    for op in ops {
        match *op {
            Op::Write(reg, val) => {
                if i2c.write_async(addr, [reg, val]).await.is_err() {
                    return false;
                }
            }
            Op::DelayMs(ms) => Timer::after_millis(ms.into()).await,
            Op::Set(Line::Enable, on) => lines.enable.set_level(active_low(on)),
            Op::Set(Line::Mute, on) => lines.mute.set_level(active_low(on)),
        }
    }
    true
}

fn active_low(on: bool) -> Level {
    if on { Level::Low } else { Level::High }
}

async fn probe(i2c: &mut I2c<'static, I2C1, i2c::Async>) -> Option<(Amp, u8)> {
    for (amp, addr) in amp::PROBE {
        let mut b = [0u8];
        if i2c.write_read_async(addr, [0u8], &mut b).await.is_ok() {
            return Some((amp, addr));
        }
    }
    None
}

/// Owns the amplifier: sets it up while the I2S clocks already run, keeps it muted
/// outside a stream and until the ring plays, and follows the host volume and mute.
async fn amplifier(
    mut i2c: I2c<'static, I2C1, i2c::Async>,
    enable: Output<'static>,
    mute: Output<'static>,
) -> ! {
    let mut lines = AmpLines { enable, mute };
    let mut vol = volume::DEFAULT;
    let mut host_mute = false;
    let mut streaming = false;
    let mut playing = false;
    let mut powered = false;
    let mut bus = false;
    let mut found = None;
    loop {
        if found.is_none() {
            found = probe(&mut i2c).await;
            AMP_FOUND.store(found.is_some(), Ordering::Relaxed);
        }
        let event = if streaming && !playing {
            match select(EVENTS.receive(), Timer::after_millis(1)).await {
                Either::First(e) => Some(e),
                Either::Second(()) => None,
            }
        } else if found.is_none() {
            match select(EVENTS.receive(), Timer::after_secs(1)).await {
                Either::First(e) => Some(e),
                Either::Second(()) => None,
            }
        } else {
            Some(EVENTS.receive().await)
        };
        let was_muted = !powered || host_mute || !playing;
        match event {
            Some(Event::Control(Change::Volume(v))) => vol = v,
            Some(Event::Control(Change::Mute(m))) => host_mute = m,
            Some(Event::Control(Change::Rate(_))) => {}
            Some(Event::Streaming(s)) => streaming = s,
            Some(Event::Bus(active)) => bus = active,
            None => {}
        }
        playing = streaming && RING.is_running();
        let Some((amp, addr)) = found else { continue };
        if bus && !powered {
            powered = run(&mut i2c, addr, &mut lines, amp.power_up(vol).as_slice()).await;
            if !powered {
                found = None;
            }
            continue;
        }
        if !bus && powered {
            run(&mut i2c, addr, &mut lines, amp.power_down().as_slice()).await;
            powered = false;
        }
        if !powered {
            continue;
        }
        let muted = host_mute || !playing;
        if (muted != was_muted || matches!(event, Some(Event::Control(Change::Volume(_)))))
            && !run(
                &mut i2c,
                addr,
                &mut lines,
                amp.output(vol, muted).as_slice(),
            )
            .await
        {
            found = None;
            powered = false;
        }
    }
}

#[embassy_executor::task]
async fn led(
    mut ws: PioWs2812<'static, PIO1, 0, 1, LedOrder>,
    mut board_led: Output<'static>,
    error: Input<'static>,
) -> ! {
    let mut tick = Ticker::every(Duration::from_millis(100));
    loop {
        let playing = RING.is_running();
        // The error line idles high through its pull-up when the amplifier board does not
        // bring it out.
        let colour = if !AMP_FOUND.load(Ordering::Relaxed) || error.is_low() {
            RGB8::new(16, 0, 0)
        } else if playing {
            RGB8::new(0, 16, 0)
        } else if USB_ACTIVE.load(Ordering::Relaxed) {
            RGB8::new(0, 0, 16)
        } else {
            RGB8::new(4, 4, 4)
        };
        ws.write(&[colour]).await;
        board_led.set_level(if playing { Level::High } else { Level::Low });
        tick.next().await;
    }
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    cortex_m::peripheral::SCB::sys_reset()
}
