//! Amplifier I2C bus with the failure policy of `melosik_bridge_core::bus`, shared by the
//! bridge and the bench scan tool.

use embassy_rp::Peri;
use embassy_rp::gpio::{Flex, Pull};
use embassy_rp::i2c::{self, I2c};
use embassy_rp::peripherals::{I2C1, PIN_6, PIN_7};
use embassy_time::{Duration, Instant, TimeoutError, block_for, with_timeout};
use melosik_bridge_core::bus::{self, Failure, Trace};
use melosik_bridge_core::lines::{Line, Pins};
use melosik_bridge_core::scan::Issue;

use crate::Irqs;

pub const I2C_TIMEOUT: Duration = Duration::from_millis(20);

pub type Controller<'a> = I2c<'a, I2C1, i2c::Async>;

/// GP7 SCL, GP6 SDA. The pins stay here so the controller can be dropped and the lines
/// driven by hand.
pub struct Bus {
    i2c: Peri<'static, I2C1>,
    scl: Peri<'static, PIN_7>,
    sda: Peri<'static, PIN_6>,
}

/// Both lines as plain GPIO, open drain by hand: low is an output, released is an input.
pub struct GpioLines<'a> {
    pub sda: Flex<'a>,
    pub scl: Flex<'a>,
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

fn outcome<T>(r: Result<Result<T, i2c::Error>, TimeoutError>) -> Result<T, Issue> {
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

impl Bus {
    pub fn new(
        i2c: Peri<'static, I2C1>,
        scl: Peri<'static, PIN_7>,
        sda: Peri<'static, PIN_6>,
    ) -> Self {
        Bus { i2c, scl, sda }
    }

    /// Both lines released, driven low only by `set_as_output`.
    pub fn gpio(&mut self, pull: Pull) -> GpioLines<'_> {
        let mut pins = GpioLines {
            sda: Flex::new(self.sda.reborrow()),
            scl: Flex::new(self.scl.reborrow()),
        };
        for pin in [&mut pins.sda, &mut pins.scl] {
            pin.set_pull(pull);
            pin.set_low();
            pin.set_as_input();
        }
        pins
    }

    /// Making the controller resets the I2C block, so each transfer starts from a known
    /// state whatever the last one left.
    fn open(&mut self) -> Controller<'_> {
        let mut cfg = i2c::Config::default();
        cfg.frequency = 100_000;
        // The internal pull-ups (50 to 80 kOhm) are only a backstop, too weak for the bus on
        // their own: the amplifier board or external resistors pull it up.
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

    /// Runs `op` on a fresh controller, bounded by `I2C_TIMEOUT` per attempt. A failure other
    /// than a NACK frees the bus by hand and is tried once more; the trace keeps every failed
    /// attempt. The recovery busy-waits: about 40 us on an idle bus, 1.2 ms at worst per
    /// recovery, up to two per transfer (about 2.4 ms).
    pub async fn transfer<T>(
        &mut self,
        mut op: impl AsyncFnMut(&mut Controller<'_>) -> Result<T, i2c::Error>,
    ) -> (Result<T, Issue>, Trace) {
        let mut trace = Trace::default();
        let mut tried = 0;
        loop {
            tried += 1;
            let result = {
                let mut i2c = self.open();
                outcome(with_timeout(I2C_TIMEOUT, op(&mut i2c)).await)
            };
            let issue = match result {
                Ok(v) => return (Ok(v), trace),
                Err(issue) => issue,
            };
            let mut pins = self.gpio(Pull::Up);
            let lines = bus::levels(&mut pins);
            let recovery = bus::recovers(issue).then(|| bus::recover(&mut pins));
            trace.push(Failure {
                issue,
                lines,
                recovery,
            });
            if !bus::retries(issue, tried) {
                return (Err(issue), trace);
            }
        }
    }

    pub async fn write_reg(&mut self, addr: u8, reg: u8, val: u8) -> (Result<(), Issue>, Trace) {
        self.transfer(async |i2c| i2c.write_async(addr, [reg, val]).await)
            .await
    }

    pub async fn read_reg(&mut self, addr: u8, reg: u8) -> (Result<u8, Issue>, Trace) {
        self.transfer(async |i2c| {
            let mut b = [0u8];
            i2c.write_read_async(addr, [reg], &mut b)
                .await
                .map(|()| b[0])
        })
        .await
    }
}
