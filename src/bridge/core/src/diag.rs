//! Diagnostics over the bridge's USB serial port: status lines, amplifier events, register
//! dumps and the commands. The line fields are described in the bridge README.

use core::fmt::{self, Write};

use crate::amp::{Amp, Lines, Regs};
use crate::command::{Clear, DataTest, Doubt};
use crate::control::{Action, Outcome};
use crate::format::SampleFormat;
use crate::indicator::{AmpState, Status};
use crate::mute_pin;

/// Registers read per dump note, so that the amplifier task serves a dump in short bursts
/// between its checks.
pub const DUMP_CHUNK: usize = 8;
/// Longest command line kept; a longer one is refused whole.
pub const COMMAND_MAX: usize = 16;
/// Capacity of one line of text.
pub const TEXT_BYTES: usize = 1280;

/// "no error", or the names of the set bits; a bit beyond `names` is "unknown".
pub fn decode_bits(v: u8, names: &[&str], out: &mut impl Write) -> fmt::Result {
    if v == 0 {
        return write!(out, "no error");
    }
    let mut sep = "";
    for bit in 0..8 {
        if v >> bit & 1 == 1 {
            let name = names.get(bit).copied().unwrap_or("unknown");
            write!(out, "{sep}bit {bit} {name}")?;
            sep = ", ";
        }
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Dump,
    Clear,
    DataTest,
    /// Hold the mute pin low while the sound plays.
    MuteTest,
    /// Restart in the ROM's USB boot mode.
    Bootsel,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    Unknown,
    TooLong,
    NotPowered,
    NoAccumulator,
    ErrorActive,
    DcProtection,
    NoDataTest,
    Muted,
    NoMutePin,
    AlreadyMuted,
    /// The error line cut the amplifier during the command.
    Cut,
}

/// Splits the serial input into command lines, ended by CR or LF.
#[derive(Clone, Copy, Debug, Default)]
pub struct CommandReader {
    line: [u8; COMMAND_MAX],
    len: usize,
    too_long: bool,
}

impl CommandReader {
    pub const fn new() -> CommandReader {
        CommandReader {
            line: [0; COMMAND_MAX],
            len: 0,
            too_long: false,
        }
    }

    /// The command a line ends with; an empty line, as CR LF leaves, gives none.
    pub fn push(&mut self, b: u8) -> Option<Result<Command, Refusal>> {
        if b != b'\r' && b != b'\n' {
            if self.len < COMMAND_MAX {
                self.line[self.len] = b;
                self.len += 1;
            } else {
                self.too_long = true;
            }
            return None;
        }
        let line = &self.line[..self.len];
        let r = if self.too_long {
            Some(Err(Refusal::TooLong))
        } else {
            parse(line)
        };
        self.len = 0;
        self.too_long = false;
        r
    }
}

fn parse(line: &[u8]) -> Option<Result<Command, Refusal>> {
    match line.trim_ascii() {
        b"" => None,
        b"d" => Some(Ok(Command::Dump)),
        b"c" => Some(Ok(Command::Clear)),
        b"t" => Some(Ok(Command::DataTest)),
        b"m" => Some(Ok(Command::MuteTest)),
        b"bootsel" => Some(Ok(Command::Bootsel)),
        _ => Some(Err(Refusal::Unknown)),
    }
}

/// One register as last read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Read {
    Unread,
    Failed,
    Value(u8),
}

impl From<Option<u8>> for Read {
    fn from(v: Option<u8>) -> Read {
        v.map_or(Read::Failed, Read::Value)
    }
}

/// What the last check read: the error register and each written register. A register read
/// twice to confirm a value keeps the second read, the one the check judges.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Readings {
    error_reg: Option<u8>,
    error: Read,
    regs: [(u8, u8, Read); Regs::CAPACITY],
    len: usize,
}

impl Default for Readings {
    fn default() -> Self {
        Self::new()
    }
}

impl Readings {
    pub const fn new() -> Readings {
        Readings {
            error_reg: None,
            error: Read::Unread,
            regs: [(0, 0, Read::Unread); Regs::CAPACITY],
            len: 0,
        }
    }

    /// A check is about to read `error_reg` then the `expected` registers.
    pub fn start(&mut self, error_reg: Option<u8>, expected: &[(u8, u8)]) {
        *self = Readings::new();
        self.error_reg = error_reg;
        for &(reg, want) in expected.iter().take(Regs::CAPACITY) {
            self.regs[self.len] = (reg, want, Read::Unread);
            self.len += 1;
        }
    }

    pub fn record(&mut self, reg: u8, v: Option<u8>) {
        if self.error_reg == Some(reg) {
            self.error = v.into();
        } else if let Some(r) = self.regs[..self.len].iter_mut().find(|r| r.0 == reg) {
            r.2 = v.into();
        }
    }

    /// The live error register, `None` when the amplifier has none.
    pub fn error(&self) -> Option<Read> {
        self.error_reg.map(|_| self.error)
    }

    fn write_regs(&self, out: &mut impl Write) -> fmt::Result {
        let mut sep = "";
        for &(reg, want, read) in &self.regs[..self.len] {
            write!(out, "{sep}{reg:#04x}=")?;
            match read {
                Read::Value(v) if v == want => write!(out, "{v:#04x} ok")?,
                Read::Value(v) => write!(out, "{v:#04x} want {want:#04x}")?,
                Read::Failed => write!(out, "failed")?,
                Read::Unread => write!(out, "unread")?,
            }
            sep = ", ";
        }
        Ok(())
    }
}

/// Something the amplifier task did that a line reports at once.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Starting,
    Started,
    Stopping,
    Stopped,
    /// The error line fell and cut the amplifier.
    ErrorLine,
    Found,
    PowerUp,
    PowerDown,
    Rate(u32),
    CheckOk,
    Settling,
    Fault,
    Reset,
    /// An I2C transfer of this action failed and the amplifier was dropped or made safe.
    Failed(Action),
}

/// Turns supervision results into events, each change reported once.
#[derive(Clone, Copy, Debug, Default)]
pub struct Tracker {
    ok: bool,
    settling: bool,
    stopping: bool,
}

impl Tracker {
    pub const fn new() -> Tracker {
        Tracker {
            ok: false,
            settling: false,
            stopping: false,
        }
    }

    /// `safe` is what `Supervisor::report` returned for this action.
    pub fn on(&mut self, action: Action, outcome: Outcome, safe: bool) -> Option<Event> {
        let was_ok = self.ok;
        let was_settling = self.settling;
        if !matches!(
            action,
            Action::Check { .. }
                | Action::LineCheck { .. }
                | Action::Wait(_)
                | Action::Output { .. }
        ) {
            // A new cycle: the next clean check is news again.
            self.ok = false;
            self.settling = false;
        }
        match (action, outcome) {
            (_, Outcome::ErrorLine) => {
                self.ok = false;
                Some(Event::ErrorLine)
            }
            (Action::Wait(_) | Action::Cut | Action::Restart | Action::Detect, _)
            | (_, Outcome::NotApplied) => None,
            (Action::Start { step: 0 }, _) => Some(Event::Starting),
            (Action::Start { .. }, _) => action.is_last_step().then_some(Event::Started),
            // After a cut the sequence begins past its first steps.
            (Action::Stop { .. }, _) => {
                let begun = self.stopping;
                self.stopping = !action.is_last_step();
                match (begun, self.stopping) {
                    (false, _) => Some(Event::Stopping),
                    (true, false) => Some(Event::Stopped),
                    (true, true) => None,
                }
            }
            (Action::Retime { rate }, o) if o != Outcome::NotAppliedFailed => {
                Some(Event::Rate(rate))
            }
            (Action::Probe, Outcome::Failed) => None,
            (Action::Check { .. }, Outcome::Failed) if !safe => None,
            (Action::Retime { .. }, _) | (_, Outcome::Failed) => {
                self.ok = false;
                Some(Event::Failed(action))
            }
            (Action::Probe, _) => Some(Event::Found),
            (Action::PowerUp { .. }, _) => Some(Event::PowerUp),
            (Action::PowerDown, _) => Some(Event::PowerDown),
            (Action::Output { .. }, _) => None,
            (Action::Check { .. }, Outcome::Done) => {
                self.ok = true;
                self.settling = false;
                (!was_ok).then_some(Event::CheckOk)
            }
            // Clean registers, but the line is low: not a passed check.
            (Action::LineCheck { .. }, Outcome::Done) => {
                self.settling = false;
                None
            }
            (Action::Check { .. } | Action::LineCheck { .. }, Outcome::Settling) if !safe => {
                self.ok = false;
                self.settling = true;
                (!was_settling).then_some(Event::Settling)
            }
            (Action::Check { .. } | Action::LineCheck { .. }, Outcome::Reset) => {
                self.ok = false;
                Some(Event::Reset)
            }
            (Action::Check { .. } | Action::LineCheck { .. }, _) => {
                self.ok = false;
                Some(Event::Fault)
            }
        }
    }
}

/// What the amplifier task publishes for the status line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AmpView {
    /// Model and I2C address, once found.
    pub amp: Option<(Amp, u8)>,
    pub readings: Readings,
    pub accumulator: Read,
    /// What the control lines are driven to.
    pub lines: Lines,
    /// A test holds the Amp4's mute pin low, whatever `lines.mute` says.
    pub mute_test: bool,
}

impl AmpView {
    pub const fn new() -> AmpView {
        AmpView {
            amp: None,
            readings: Readings::new(),
            accumulator: Read::Unread,
            lines: Lines::SAFE,
            mute_test: false,
        }
    }
}

impl Default for AmpView {
    fn default() -> Self {
        Self::new()
    }
}

/// Everything a status line shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct View {
    pub uptime_ms: u64,
    pub amp: AmpView,
    /// What supervision reports, before the error line is taken into account.
    pub reported: AmpState,
    /// `None` while its level means nothing: see `Supervisor::line_unused`.
    pub error_line_low: Option<bool>,
    /// Falls of the error line since power-up.
    pub error_falls: u32,
    /// What the LED shows; its `amp` takes the error line into account.
    pub led: Status,
    /// Zero while the rate changes.
    pub rate: u32,
    /// `None` while the host streams nothing.
    pub format: Option<SampleFormat>,
    pub volume: i16,
    pub mute: bool,
    pub i2c_failed: u32,
    pub recoveries: u32,
    pub check_fails: u8,
    /// Lines lost since power-up because the host did not read them.
    pub dropped: u32,
    pub version: &'static str,
}

/// The LED colour and why it has it.
pub fn led_reason(v: &View) -> &'static str {
    match (v.led.amp, v.reported, v.error_line_low) {
        (AmpState::Missing, ..) => "red blinking: no amplifier answers",
        (AmpState::Fault, AmpState::Fault, Some(true)) => {
            "red: amplifier reports an error, error line low"
        }
        (AmpState::Fault, AmpState::Fault, _) => {
            "red: amplifier reports an error or keeps resetting"
        }
        (AmpState::Fault, ..) => "red: error line low",
        (AmpState::Ok | AmpState::Off, ..) if v.led.playing => "green: playing",
        (AmpState::Ok | AmpState::Off, ..) if v.led.usb => "blue: host connected, not playing",
        (AmpState::Ok | AmpState::Off, ..) => "grey: no host",
    }
}

fn state_name(s: AmpState) -> &'static str {
    match s {
        AmpState::Off => "off",
        AmpState::Missing => "missing",
        AmpState::Fault => "fault",
        AmpState::Ok => "ok",
    }
}

fn action_name(a: Action) -> &'static str {
    match a {
        Action::Start { .. } => "start",
        Action::Stop { .. } => "stop",
        Action::Detect => "detection",
        Action::Probe => "probe",
        Action::PowerUp { .. } => "power-up",
        Action::PowerDown => "power-down",
        Action::Retime { .. } => "rate change",
        Action::Output { .. } => "volume",
        Action::Check { .. } => "check",
        Action::LineCheck { .. } => "error-line check",
        Action::Cut => "cut",
        Action::Restart => "restart",
        Action::Wait(_) => "wait",
    }
}

fn write_event(e: Event, out: &mut impl Write) -> fmt::Result {
    match e {
        Event::Starting => write!(out, "starting"),
        Event::Started => write!(out, "started"),
        Event::Stopping => write!(out, "stopping"),
        Event::Stopped => write!(out, "stopped"),
        Event::ErrorLine => write!(out, "error line fell"),
        Event::Found => write!(out, "found"),
        Event::PowerUp => write!(out, "power-up"),
        Event::PowerDown => write!(out, "power-down"),
        Event::Rate(r) => write!(out, "rate {r}"),
        Event::CheckOk => write!(out, "check passed"),
        Event::Settling => write!(out, "PLL settling"),
        Event::Fault => write!(out, "fault"),
        Event::Reset => write!(out, "amplifier reset"),
        Event::Failed(a) => write!(out, "I2C failed during {}", action_name(a)),
    }
}

fn write_errors(r: Option<Read>, amp: Option<Amp>, out: &mut impl Write) -> fmt::Result {
    match r {
        None => write!(out, "none"),
        Some(Read::Unread) => write!(out, "unread"),
        Some(Read::Failed) => write!(out, "failed"),
        Some(Read::Value(v)) => {
            write!(out, "{v:#04x} (")?;
            match amp {
                Some(Amp::Ma12070p) => decode_bits(v, &crate::amp::MA12070P_ERROR_BITS, out)?,
                _ => decode_bits(v, &[], out)?,
            }
            write!(out, ")")
        }
    }
}

/// Volume in 1/256 dB, as the host sets it, to the hundredth of a dB.
fn write_volume(v: i16, out: &mut impl Write) -> fmt::Result {
    let a = i32::from(v).unsigned_abs();
    let sign = if v < 0 { "-" } else { "" };
    write!(out, "{sign}{}.{:02}dB", a / 256, a % 256 * 100 / 256)
}

fn on_off(on: bool) -> &'static str {
    if on { "on" } else { "off" }
}

/// One status line, ended by a newline; `event` names what made it, when not the period.
pub fn write_line(v: &View, event: Option<Event>, out: &mut impl Write) -> fmt::Result {
    write!(out, "t={}.{:03}", v.uptime_ms / 1000, v.uptime_ms % 1000)?;
    if let Some(e) = event {
        write!(out, " event=")?;
        write_event(e, out)?;
    }
    let model = v.amp.amp.map(|(a, _)| a);
    match v.amp.amp {
        Some((a, addr)) => write!(out, " amp={}@{addr:#04x}", a.name())?,
        None => write!(out, " amp=none")?,
    }
    write!(
        out,
        " state={} led={}",
        state_name(v.reported),
        led_reason(v)
    )?;
    write!(
        out,
        " error-line={} error-falls={} booster={} enable={} mute-line={} clocks={}",
        match v.error_line_low {
            Some(true) => "low",
            Some(false) => "high",
            None => "unused",
        },
        v.error_falls,
        on_off(v.amp.lines.booster),
        on_off(v.amp.lines.enable),
        match (v.amp.mute_test, v.amp.lines.mute) {
            (true, _) => "held-by-test",
            (false, true) => "held",
            (false, false) => "released",
        },
        if v.amp.lines.clocks {
            "running"
        } else {
            "stopped"
        },
    )?;
    write!(out, " errors=")?;
    write_errors(v.amp.readings.error(), model, out)?;
    write!(out, " accumulated=")?;
    let acc = model.and_then(Amp::accumulator).map(|_| v.amp.accumulator);
    write_errors(acc, model, out)?;
    write!(out, " regs=[")?;
    v.amp.readings.write_regs(out)?;
    write!(out, "]")?;
    match v.rate {
        0 => write!(out, " rate=changing")?,
        r => write!(out, " rate={r}")?,
    }
    match v.format {
        Some(f) => write!(out, " format={}-bit", f.bit_resolution())?,
        None => write!(out, " format=idle")?,
    }
    write!(out, " volume=")?;
    write_volume(v.volume, out)?;
    writeln!(
        out,
        " mute={} underruns={} overruns={} resets={} i2c-failed={} i2c-recoveries={} \
         failed-checks={} dropped={} version={}",
        if v.mute { "yes" } else { "no" },
        v.led.underruns,
        v.led.overruns,
        v.led.panics,
        v.i2c_failed,
        v.recoveries,
        v.check_fails,
        v.dropped,
        v.version,
    )
}

/// What the amplifier task sends to the serial port besides the periodic line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Note {
    Event(Event),
    /// Registers of a dump, in order; `last` closes it.
    Dump {
        regs: [(u8, Read); DUMP_CHUNK],
        len: usize,
        last: bool,
    },
    Clear(Clear),
    DataTest(DataTest),
    MuteTestStarted,
    MuteTestOver,
    Refused(Refusal),
    Restarting,
}

/// Splits a dump of `regs` into notes, one per call of `next`.
#[derive(Clone, Copy, Debug)]
pub struct Dump {
    regs: &'static [u8],
    next: usize,
}

impl Dump {
    pub const fn new(regs: &'static [u8]) -> Dump {
        Dump { regs, next: 0 }
    }

    /// Registers to read for the next note; empty once the dump is done.
    pub fn chunk(&self) -> &'static [u8] {
        let end = (self.next + DUMP_CHUNK).min(self.regs.len());
        &self.regs[self.next..end]
    }

    /// The note for the chunk just read, `values` in the order of `chunk`.
    pub fn note(&mut self, values: &[Option<u8>]) -> Note {
        let chunk = self.chunk();
        let mut regs = [(0, Read::Unread); DUMP_CHUNK];
        for (i, &reg) in chunk.iter().enumerate() {
            let v = values.get(i).copied().map_or(Read::Unread, Read::from);
            regs[i] = (reg, v);
        }
        self.next += chunk.len();
        Note::Dump {
            regs,
            len: chunk.len(),
            last: self.next >= self.regs.len(),
        }
    }
}

/// Text of a note, ended by a newline. Event notes are full status lines: see `write_line`.
pub fn write_note(n: &Note, out: &mut impl Write) -> fmt::Result {
    match *n {
        Note::Event(_) => Ok(()),
        Note::Dump { regs, len, last } => {
            write!(out, "dump")?;
            for &(reg, v) in &regs[..len.min(DUMP_CHUNK)] {
                match v {
                    Read::Value(v) => write!(out, " {reg:#04x}={v:#04x}")?,
                    Read::Failed => write!(out, " {reg:#04x}=failed")?,
                    Read::Unread => write!(out, " {reg:#04x}=unread")?,
                }
            }
            if last {
                write!(out, " end")?;
            }
            writeln!(out)
        }
        Note::Clear(Clear::NotRead) => {
            writeln!(
                out,
                "not cleared: a register was not read reliably, nothing written"
            )
        }
        Note::Clear(Clear::NotWritten) => {
            writeln!(out, "not cleared: a register write failed, send c again")
        }
        Note::Clear(Clear::Done(r)) => {
            write!(out, "cleared accumulated=")?;
            write_errors(Some(r), Some(Amp::Ma12070p), out)?;
            writeln!(out)
        }
        Note::DataTest(t) => write_data_test(&t, out),
        Note::MuteTestStarted => writeln!(
            out,
            "mute test: pin held low for {} s, the registers are left alone",
            mute_pin::TEST_MS / 1000
        ),
        Note::MuteTestOver => writeln!(out, "mute test: over, the normal mute applies again"),
        Note::Restarting => writeln!(out, "bootsel: restarting"),
        Note::Refused(r) => writeln!(
            out,
            "refused: {}",
            match r {
                Refusal::Unknown =>
                    "unknown command; d dumps the registers, c clears the accumulator, t tests the I2S data, m tests the mute pin, bootsel restarts for flashing",
                Refusal::TooLong => "line too long",
                Refusal::NotPowered => "amplifier not powered",
                Refusal::NoAccumulator => "this amplifier has no error accumulator",
                Refusal::ErrorActive =>
                    "amplifier reports an error (0x7C not zero), see errors= in the status line",
                Refusal::DcProtection =>
                    "DC protection has tripped (0x6D bit 7): clearing would restart the power stage",
                Refusal::NoDataTest => "this amplifier has no data test",
                Refusal::Muted =>
                    "amplifier muted (nothing playing, or volume too low), the test would see no data",
                Refusal::NoMutePin => "this amplifier has no mute pin",
                Refusal::AlreadyMuted =>
                    "amplifier already muted (nothing playing, or volume too low), play a sound first",
                Refusal::Cut =>
                    "the error line fell and cut the amplifier during the command, its registers are lost",
            }
        ),
    }
}

fn write_data_test(t: &DataTest, out: &mut impl Write) -> fmt::Result {
    write!(out, "data: ")?;
    let restored = match *t {
        DataTest::NotRead => {
            return writeln!(
                out,
                "not tested, a register was not read reliably, nothing written"
            );
        }
        DataTest::NotTested { why, restored } => {
            let why = match why {
                Doubt::Transfers => "too many transfers failed",
                Doubt::Registers => "the amplifier was reset or muted during the test",
                Doubt::Stream => "the stream stopped or changed during the test",
            };
            write!(out, "not tested, {why}")?;
            restored
        }
        DataTest::Done {
            active,
            raw,
            restored,
        } => {
            let mut sep = "";
            for (i, name) in ["L", "R", "1L", "1R"].iter().enumerate() {
                if active >> i & 1 == 1 {
                    write!(out, "{sep}{name}")?;
                    sep = "+";
                }
            }
            let state = if active == 0 {
                "none (limiter saw nothing above -100 dBFS)"
            } else {
                " active"
            };
            write!(out, "{state} raw={raw:#04x}")?;
            restored
        }
    };
    if !restored {
        write!(
            out,
            "; restoring the registers failed, the bridge will write them again"
        )?;
    }
    writeln!(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::amp::MA12070P_ERROR_BITS;
    use crate::amp::STOP_AFTER_CUT;
    use crate::scan::Buf;

    fn text(f: impl FnOnce(&mut Buf<TEXT_BYTES>) -> fmt::Result) -> String {
        let mut b = Buf::<TEXT_BYTES>::new();
        f(&mut b).unwrap();
        assert!(!b.truncated());
        String::from_utf8(b.as_bytes().to_vec()).unwrap()
    }

    fn bits(v: u8, names: &[&str]) -> String {
        text(|b| decode_bits(v, names, b))
    }

    #[test]
    fn each_error_bit_has_its_name() {
        assert_eq!(bits(0, &MA12070P_ERROR_BITS), "no error");
        for (bit, name) in MA12070P_ERROR_BITS.iter().enumerate() {
            assert_eq!(
                bits(1 << bit, &MA12070P_ERROR_BITS),
                format!("bit {bit} {name}")
            );
        }
        assert_eq!(
            bits(0x05, &MA12070P_ERROR_BITS),
            "bit 0 flying capacitor over-voltage, bit 2 PLL error"
        );
    }

    #[test]
    fn bits_without_a_name_are_unknown() {
        assert_eq!(bits(0x81, &["a"]), "bit 0 a, bit 7 unknown");
        assert_eq!(bits(0x02, &[]), "bit 1 unknown");
    }

    fn feed(r: &mut CommandReader, s: &[u8], want: &[Result<Command, Refusal>]) {
        let got: Vec<_> = s.iter().filter_map(|b| r.push(*b)).collect();
        assert_eq!(got, want, "{:?}", String::from_utf8_lossy(s));
    }

    const UNKNOWN: Result<Command, Refusal> = Err(Refusal::Unknown);

    #[test]
    fn commands_are_one_letter_lines() {
        let mut r = CommandReader::new();
        feed(&mut r, b"d\n", &[Ok(Command::Dump)]);
        feed(&mut r, b"c\r\n", &[Ok(Command::Clear)]);
        feed(&mut r, b" d \r", &[Ok(Command::Dump)]);
        feed(&mut r, b"t\r\n", &[Ok(Command::DataTest)]);
        feed(&mut r, b"m\n", &[Ok(Command::MuteTest)]);
        feed(&mut r, b"x\nD\ndc\nM\nmm\n", &[UNKNOWN; 5]);
    }

    #[test]
    fn bootsel_is_taken_as_a_whole_word() {
        let mut r = CommandReader::new();
        for line in [
            &b"bootsel\n"[..],
            b"bootsel\r",
            b"bootsel\r\n",
            b" bootsel \n",
        ] {
            feed(&mut r, line, &[Ok(Command::Bootsel)]);
        }
        feed(
            &mut r,
            b"boot\nbootsell\nbootsel x\nBOOTSEL\nbootsle\nootsel\n",
            &[UNKNOWN; 6],
        );
    }

    #[test]
    fn empty_lines_are_ignored() {
        let mut r = CommandReader::new();
        feed(&mut r, b"\n\r\n  \n", &[]);
    }

    #[test]
    fn a_too_long_line_is_refused_whole() {
        let mut r = CommandReader::new();
        feed(&mut r, &[b'd'; COMMAND_MAX], &[]);
        feed(&mut r, b"\n", &[UNKNOWN]);
        let mut long = vec![b'c'; COMMAND_MAX + 1];
        long.push(b'\n');
        feed(&mut r, &long, &[Err(Refusal::TooLong)]);
        feed(&mut r, b"c\n", &[Ok(Command::Clear)]);
    }

    #[test]
    fn readings_keep_the_confirming_read() {
        let mut r = Readings::new();
        assert_eq!(r.error(), None);
        r.start(Some(0x7C), &[(0x35, 0x08), (0x36, 0x01), (0x40, 0x2C)]);
        assert_eq!(r.error(), Some(Read::Unread));
        r.record(0x7C, Some(0x04));
        r.record(0x7C, Some(0));
        r.record(0x35, Some(0x08));
        r.record(0x36, Some(0x81));
        r.record(0x36, Some(0x81));
        r.record(0x6D, Some(0xFF));
        assert_eq!(r.error(), Some(Read::Value(0)));
        assert_eq!(
            text(|b| r.write_regs(b)),
            "0x35=0x08 ok, 0x36=0x81 want 0x01, 0x40=unread"
        );
        r.record(0x40, None);
        assert_eq!(
            text(|b| r.write_regs(b)),
            "0x35=0x08 ok, 0x36=0x81 want 0x01, 0x40=failed"
        );
        r.start(None, &[(0x3D, 0x30)]);
        r.record(0x3D, Some(0x30));
        assert_eq!(r.error(), None);
        assert_eq!(text(|b| r.write_regs(b)), "0x3d=0x30 ok");
    }

    #[test]
    fn readings_hold_every_expected_register() {
        let mut r = Readings::new();
        let regs: Vec<(u8, u8)> = (0..Regs::CAPACITY as u8 + 2).map(|i| (i, i)).collect();
        r.start(Some(0x7C), &regs);
        for (reg, v) in &regs {
            r.record(*reg, Some(*v));
        }
        assert_eq!(
            text(|b| r.write_regs(b)).matches(" ok").count(),
            Regs::CAPACITY
        );
        for amp in [Amp::Ma12070p, Amp::Tas5756m] {
            let e = amp.expected(0, false);
            r.start(amp.error_register(), e.as_slice());
            assert_eq!(r.len, e.as_slice().len());
        }
    }

    const CHECK: Action = Action::Check {
        volume: 0,
        mute: false,
    };

    const LINE_CHECK: Action = Action::LineCheck {
        volume: 0,
        mute: false,
    };

    /// Events of the steps from `first` on, all successful.
    fn sequence(t: &mut Tracker, step: fn(u8) -> Action, first: u8) -> Vec<Event> {
        (first..)
            .map(step)
            .take_while(|a| a.op().is_some())
            .filter_map(|a| t.on(a, Outcome::Done, false))
            .collect()
    }

    #[test]
    fn the_supply_sequences_report_their_ends() {
        let start = |step| Action::Start { step };
        let stop = |step| Action::Stop { step };
        let mut t = Tracker::new();
        for _ in 0..2 {
            assert_eq!(
                sequence(&mut t, start, 0),
                [Event::Starting, Event::Started]
            );
            assert_eq!(sequence(&mut t, stop, 0), [Event::Stopping, Event::Stopped]);
        }
        // An error line, then the rest of the stop sequence.
        assert_eq!(
            t.on(Action::Wait(1), Outcome::ErrorLine, true),
            Some(Event::ErrorLine)
        );
        assert_eq!(
            sequence(&mut t, stop, STOP_AFTER_CUT as u8),
            [Event::Stopping, Event::Stopped]
        );
        // A start given up on the way.
        t.on(start(0), Outcome::Done, false);
        assert_eq!(sequence(&mut t, stop, 0), [Event::Stopping, Event::Stopped]);
    }

    #[test]
    fn a_line_check_is_never_a_passed_check() {
        let mut t = Tracker::new();
        assert_eq!(t.on(LINE_CHECK, Outcome::Done, false), None);
        assert_eq!(
            t.on(LINE_CHECK, Outcome::Settling, false),
            Some(Event::Settling)
        );
        assert_eq!(t.on(CHECK, Outcome::Settling, false), None);
        assert_eq!(t.on(LINE_CHECK, Outcome::Done, false), None);
        assert_eq!(t.on(CHECK, Outcome::Done, false), Some(Event::CheckOk));
        assert_eq!(t.on(LINE_CHECK, Outcome::Fault, true), Some(Event::Fault));
        assert_eq!(t.on(LINE_CHECK, Outcome::Reset, false), Some(Event::Reset));
        assert_eq!(
            t.on(LINE_CHECK, Outcome::Failed, true),
            Some(Event::Failed(LINE_CHECK))
        );
        assert_eq!(t.on(Action::Cut, Outcome::Done, false), None);
    }

    #[test]
    fn a_passing_check_is_reported_once_per_cycle() {
        let mut t = Tracker::new();
        assert_eq!(
            t.on(Action::Probe, Outcome::Done, false),
            Some(Event::Found)
        );
        assert_eq!(
            t.on(Action::PowerUp { volume: 0 }, Outcome::Done, false),
            Some(Event::PowerUp)
        );
        assert_eq!(t.on(CHECK, Outcome::Done, false), Some(Event::CheckOk));
        assert_eq!(t.on(CHECK, Outcome::Done, false), None);
        let out = Action::Output {
            volume: 0,
            mute: true,
        };
        assert_eq!(t.on(out, Outcome::Done, false), None);
        assert_eq!(t.on(Action::Wait(100), Outcome::Done, false), None);
        assert_eq!(t.on(CHECK, Outcome::Done, false), None);
        assert_eq!(
            t.on(Action::Retime { rate: 44_100 }, Outcome::Done, false),
            Some(Event::Rate(44_100))
        );
        assert_eq!(t.on(CHECK, Outcome::Done, false), Some(Event::CheckOk));
        assert_eq!(
            t.on(Action::PowerDown, Outcome::Done, false),
            Some(Event::PowerDown)
        );
        assert_eq!(
            t.on(Action::PowerUp { volume: 0 }, Outcome::Done, false),
            Some(Event::PowerUp)
        );
        assert_eq!(t.on(CHECK, Outcome::Done, false), Some(Event::CheckOk));
    }

    #[test]
    fn settling_is_reported_once_then_the_pass_or_the_fault() {
        let mut t = Tracker::new();
        assert_eq!(t.on(CHECK, Outcome::Settling, false), Some(Event::Settling));
        assert_eq!(t.on(CHECK, Outcome::Settling, false), None);
        assert_eq!(t.on(CHECK, Outcome::Done, false), Some(Event::CheckOk));
        assert_eq!(t.on(CHECK, Outcome::Settling, false), Some(Event::Settling));
        assert_eq!(t.on(CHECK, Outcome::Settling, true), Some(Event::Fault));
        assert_eq!(t.on(CHECK, Outcome::Done, false), Some(Event::CheckOk));
    }

    #[test]
    fn faults_and_resets_are_reported_each_time() {
        let mut t = Tracker::new();
        t.on(CHECK, Outcome::Done, false);
        assert_eq!(t.on(CHECK, Outcome::Fault, true), Some(Event::Fault));
        assert_eq!(t.on(CHECK, Outcome::Fault, true), Some(Event::Fault));
        assert_eq!(t.on(CHECK, Outcome::Reset, true), Some(Event::Reset));
        assert_eq!(t.on(CHECK, Outcome::Done, false), Some(Event::CheckOk));
    }

    #[test]
    fn failed_transfers_are_reported_when_they_act() {
        let mut t = Tracker::new();
        t.on(CHECK, Outcome::Done, false);
        assert_eq!(t.on(CHECK, Outcome::Failed, false), None);
        assert_eq!(t.on(CHECK, Outcome::Done, false), None);
        assert_eq!(
            t.on(CHECK, Outcome::Failed, true),
            Some(Event::Failed(CHECK))
        );
        assert_eq!(t.on(CHECK, Outcome::Done, false), Some(Event::CheckOk));
        assert_eq!(t.on(Action::Probe, Outcome::Failed, false), None);
        let up = Action::PowerUp { volume: 0 };
        assert_eq!(t.on(up, Outcome::Failed, true), Some(Event::Failed(up)));
        assert_eq!(
            t.on(Action::Retime { rate: 48_000 }, Outcome::Failed, true),
            Some(Event::Rate(48_000))
        );
        assert_eq!(
            t.on(Action::Retime { rate: 48_000 }, Outcome::NotApplied, false),
            None
        );
        let retime = Action::Retime { rate: 48_000 };
        assert_eq!(
            t.on(retime, Outcome::NotAppliedFailed, true),
            Some(Event::Failed(retime)),
            "the rate has not changed"
        );
    }

    fn view() -> View {
        let mut readings = Readings::new();
        readings.start(Some(0x7C), &[(0x35, 0x08), (0x36, 0x01)]);
        readings.record(0x7C, Some(0x04));
        readings.record(0x35, Some(0x08));
        readings.record(0x36, Some(0x81));
        View {
            uptime_ms: 12_345,
            amp: AmpView {
                amp: Some((Amp::Ma12070p, 0x20)),
                readings,
                accumulator: Read::Value(0x84),
                lines: Lines {
                    booster: true,
                    enable: true,
                    mute: false,
                    clocks: true,
                },
                mute_test: false,
            },
            reported: AmpState::Ok,
            error_line_low: Some(false),
            error_falls: 7,
            led: Status {
                usb: true,
                playing: true,
                amp: AmpState::Ok,
                panics: 1,
                underruns: 2,
                overruns: 3,
            },
            rate: 48_000,
            format: Some(SampleFormat::S24),
            volume: -20 * 256 - 64,
            mute: false,
            i2c_failed: 4,
            recoveries: 5,
            check_fails: 1,
            dropped: 6,
            version: "0.1.0+0123456789ab.grb",
        }
    }

    fn line(v: &View, e: Option<Event>) -> String {
        text(|b| write_line(v, e, b))
    }

    #[test]
    fn a_status_line_shows_every_field() {
        assert_eq!(
            line(&view(), None),
            "t=12.345 amp=MA12070P@0x20 state=ok led=green: playing error-line=high \
             error-falls=7 booster=on enable=on mute-line=released clocks=running \
             errors=0x04 (bit 2 PLL error) \
             accumulated=0x84 (bit 2 PLL error, bit 7 DC protection) \
             regs=[0x35=0x08 ok, 0x36=0x81 want 0x01] rate=48000 format=24-bit \
             volume=-20.25dB mute=no underruns=2 overruns=3 resets=1 i2c-failed=4 \
             i2c-recoveries=5 failed-checks=1 dropped=6 \
             version=0.1.0+0123456789ab.grb\n"
        );
    }

    #[test]
    fn a_status_line_tells_a_test_from_the_normal_mute() {
        let mut v = view();
        for (muted, test, want) in [
            (false, false, "released"),
            (true, false, "held"),
            (false, true, "held-by-test"),
            (true, true, "held-by-test"),
        ] {
            v.amp.lines.mute = muted;
            v.amp.mute_test = test;
            let l = line(&v, None);
            assert!(l.contains(&format!(" mute-line={want} clocks=")), "{l}");
        }
    }

    #[test]
    fn an_event_line_names_the_event() {
        let cases = [
            (Event::Starting, "starting"),
            (Event::Started, "started"),
            (Event::Stopping, "stopping"),
            (Event::Stopped, "stopped"),
            (Event::ErrorLine, "error line fell"),
            (Event::Found, "found"),
            (Event::PowerUp, "power-up"),
            (Event::PowerDown, "power-down"),
            (Event::Rate(44_100), "rate 44100"),
            (Event::CheckOk, "check passed"),
            (Event::Settling, "PLL settling"),
            (Event::Fault, "fault"),
            (Event::Reset, "amplifier reset"),
            (Event::Failed(Action::Probe), "I2C failed during probe"),
            (
                Event::Failed(Action::PowerDown),
                "I2C failed during power-down",
            ),
            (
                Event::Failed(Action::Retime { rate: 1 }),
                "I2C failed during rate change",
            ),
            (
                Event::Failed(Action::Output {
                    volume: 0,
                    mute: false,
                }),
                "I2C failed during volume",
            ),
            (Event::Failed(Action::Wait(1)), "I2C failed during wait"),
            (
                Event::Failed(Action::Start { step: 0 }),
                "I2C failed during start",
            ),
            (
                Event::Failed(Action::Stop { step: 0 }),
                "I2C failed during stop",
            ),
            (Event::Failed(Action::Cut), "I2C failed during cut"),
            (
                Event::Failed(LINE_CHECK),
                "I2C failed during error-line check",
            ),
        ];
        for (e, name) in cases {
            let l = line(&view(), Some(e));
            assert!(l.starts_with(&format!("t=12.345 event={name} amp=")), "{l}");
        }
    }

    #[test]
    fn the_dropped_count_is_shown() {
        let mut v = view();
        v.dropped = 0;
        assert!(line(&v, None).contains(" dropped=0 version="));
        v.dropped = u32::MAX;
        assert!(line(&v, None).contains(" dropped=4294967295 version="));
    }

    #[test]
    fn the_error_line_is_low_high_or_unused() {
        let mut v = view();
        assert!(line(&v, None).contains(" error-line=high "));
        v.error_line_low = Some(true);
        assert!(line(&v, None).contains(" error-line=low "));
        v.error_line_low = None;
        assert!(line(&v, None).contains(" error-line=unused "));
        // A fault of the registers does not blame a line that is not wired.
        v.reported = AmpState::Fault;
        v.led.amp = AmpState::Fault;
        assert_eq!(
            led_reason(&v),
            "red: amplifier reports an error or keeps resetting"
        );
    }

    #[test]
    fn a_detection_reports_nothing() {
        let mut t = Tracker::new();
        for outcome in [Outcome::Failed, Outcome::Done] {
            assert_eq!(t.on(Action::Detect, outcome, false), None);
        }
    }

    #[test]
    fn a_missing_amplifier_has_no_registers() {
        let mut v = view();
        v.amp = AmpView::new();
        v.reported = AmpState::Missing;
        v.led.amp = AmpState::Missing;
        v.rate = 0;
        v.format = None;
        v.mute = true;
        let l = line(&v, None);
        assert!(
            l.contains(
                " amp=none state=missing led=red blinking: no amplifier answers \
                 error-line=high error-falls=7 booster=off enable=off mute-line=held clocks=stopped \
                 errors=none accumulated=none regs=[] rate=changing \
                 format=idle volume=-20.25dB mute=yes "
            ),
            "{l}"
        );
    }

    #[test]
    fn a_tas5756m_has_no_error_registers() {
        let mut v = view();
        v.amp.amp = Some((Amp::Tas5756m, 0x4D));
        v.amp.readings.start(None, &[(0x3D, 0x30)]);
        v.amp.readings.record(0x3D, Some(0x30));
        v.format = Some(SampleFormat::S16);
        let l = line(&v, None);
        assert!(
            l.contains(
                " amp=TAS5756M@0x4d state=ok led=green: playing error-line=high \
                 error-falls=7 booster=on enable=on mute-line=released \
                 clocks=running errors=none accumulated=none regs=[0x3d=0x30 ok] rate=48000 format=16-bit "
            ),
            "{l}"
        );
    }

    #[test]
    fn error_reads_that_did_not_complete() {
        let mut v = view();
        v.amp.readings.start(Some(0x7C), &[]);
        v.amp.accumulator = Read::Failed;
        assert!(line(&v, None).contains(" errors=unread accumulated=failed regs=[] "));
        v.amp.readings.record(0x7C, None);
        v.amp.accumulator = Read::Unread;
        assert!(line(&v, None).contains(" errors=failed accumulated=unread "));
    }

    #[test]
    fn volume_to_the_hundredth_of_a_db() {
        let vol = |v| text(|b| write_volume(v, b));
        assert_eq!(vol(0), "0.00dB");
        assert_eq!(vol(-128), "-0.50dB");
        assert_eq!(vol(-1), "-0.00dB");
        assert_eq!(vol(-100 * 256), "-100.00dB");
        assert_eq!(vol(i16::MIN), "-128.00dB");
        assert_eq!(vol(256 + 64), "1.25dB");
    }

    fn reason(amp: AmpState, reported: AmpState, low: bool, usb: bool, playing: bool) -> String {
        let mut v = view();
        v.led.amp = amp;
        v.reported = reported;
        v.error_line_low = Some(low);
        v.led.usb = usb;
        v.led.playing = playing;
        led_reason(&v).to_string()
    }

    #[test]
    fn the_led_colour_has_its_reason() {
        use AmpState::*;
        assert_eq!(
            reason(Missing, Missing, true, true, true),
            "red blinking: no amplifier answers"
        );
        assert_eq!(
            reason(Fault, Fault, false, true, true),
            "red: amplifier reports an error or keeps resetting"
        );
        assert_eq!(
            reason(Fault, Fault, true, true, true),
            "red: amplifier reports an error, error line low"
        );
        assert_eq!(reason(Fault, Ok, true, true, true), "red: error line low");
        assert_eq!(reason(Ok, Ok, false, true, true), "green: playing");
        assert_eq!(
            reason(Ok, Ok, false, true, false),
            "blue: host connected, not playing"
        );
        assert_eq!(reason(Ok, Ok, false, false, false), "grey: no host");
        assert_eq!(reason(Off, Off, false, true, true), "green: playing");
        assert_eq!(
            reason(Off, Off, false, true, false),
            "blue: host connected, not playing"
        );
        assert_eq!(reason(Off, Off, true, false, false), "grey: no host");
        let v = view();
        assert!(line(&v, None).contains(" state=ok led=green: playing "));
        let mut v = view();
        v.reported = Fault;
        v.led.amp = Fault;
        assert!(line(&v, None).contains(" state=fault led=red: amplifier reports"));
        v.reported = Off;
        v.led.amp = Off;
        assert!(line(&v, None).contains(" state=off led=green: playing "));
    }

    fn note(n: &Note) -> String {
        text(|b| write_note(n, b))
    }

    #[test]
    fn a_dump_is_split_into_chunks() {
        let mut d = Dump::new(Amp::Ma12070p.dump_registers());
        let mut lines = vec![];
        while !d.chunk().is_empty() {
            let values: Vec<Option<u8>> = d.chunk().iter().map(|r| Some(*r ^ 0xFF)).collect();
            lines.push(note(&d.note(&values)));
        }
        assert_eq!(lines.len(), 128 / DUMP_CHUNK);
        assert_eq!(
            lines[0],
            "dump 0x00=0xff 0x01=0xfe 0x02=0xfd 0x03=0xfc 0x04=0xfb 0x05=0xfa 0x06=0xf9 0x07=0xf8\n"
        );
        assert!(lines[15].starts_with("dump 0x78=0x87 "));
        assert!(lines[15].ends_with(" 0x7f=0x80 end\n"));
        assert!(lines[..15].iter().all(|l| !l.contains("end")));
    }

    #[test]
    fn a_short_dump_ends_in_one_note() {
        let mut d = Dump::new(Amp::Tas5756m.dump_registers());
        assert_eq!(d.chunk().len(), 6);
        let n = d.note(&[Some(0), None, Some(0x10)]);
        assert_eq!(
            note(&n),
            "dump 0x00=0x00 0x02=failed 0x0d=0x10 0x28=unread 0x3d=unread 0x3e=unread end\n"
        );
        assert!(d.chunk().is_empty());
    }

    #[test]
    fn notes_have_their_text() {
        assert_eq!(note(&Note::Event(Event::Found)), "");
        assert_eq!(
            note(&Note::Clear(Clear::Done(Read::Value(0)))),
            "cleared accumulated=0x00 (no error)\n"
        );
        assert_eq!(
            note(&Note::Clear(Clear::Done(Read::Failed))),
            "cleared accumulated=failed\n"
        );
        assert_eq!(
            note(&Note::Clear(Clear::NotRead)),
            "not cleared: a register was not read reliably, nothing written\n"
        );
        assert_eq!(
            note(&Note::Clear(Clear::NotWritten)),
            "not cleared: a register write failed, send c again\n"
        );
        assert_eq!(note(&Note::Restarting), "bootsel: restarting\n");
        assert_eq!(
            note(&Note::MuteTestStarted),
            "mute test: pin held low for 10 s, the registers are left alone\n"
        );
        assert_eq!(
            note(&Note::MuteTestOver),
            "mute test: over, the normal mute applies again\n"
        );
        let refused = |r| note(&Note::Refused(r));
        assert_eq!(
            refused(Refusal::Unknown),
            "refused: unknown command; d dumps the registers, c clears the accumulator, t tests the I2S data, m tests the mute pin, bootsel restarts for flashing\n"
        );
        assert_eq!(refused(Refusal::TooLong), "refused: line too long\n");
        assert_eq!(
            refused(Refusal::NotPowered),
            "refused: amplifier not powered\n"
        );
        assert_eq!(
            refused(Refusal::NoAccumulator),
            "refused: this amplifier has no error accumulator\n"
        );
        assert_eq!(
            refused(Refusal::ErrorActive),
            "refused: amplifier reports an error (0x7C not zero), see errors= in the status line\n"
        );
        assert_eq!(
            refused(Refusal::DcProtection),
            "refused: DC protection has tripped (0x6D bit 7): clearing would restart the power stage\n"
        );
        assert_eq!(
            refused(Refusal::NoDataTest),
            "refused: this amplifier has no data test\n"
        );
        assert_eq!(
            refused(Refusal::Muted),
            "refused: amplifier muted (nothing playing, or volume too low), the test would see no data\n"
        );
        assert_eq!(
            refused(Refusal::NoMutePin),
            "refused: this amplifier has no mute pin\n"
        );
        assert_eq!(
            refused(Refusal::AlreadyMuted),
            "refused: amplifier already muted (nothing playing, or volume too low), play a sound first\n"
        );
        assert_eq!(
            refused(Refusal::Cut),
            "refused: the error line fell and cut the amplifier during the command, its registers are lost\n"
        );
    }

    #[test]
    fn a_data_test_reads_without_the_datasheet() {
        let done = |active, raw| {
            note(&Note::DataTest(DataTest::Done {
                active,
                raw,
                restored: true,
            }))
        };
        assert_eq!(done(0b0011, 0x30), "data: L+R active raw=0x30\n");
        assert_eq!(done(0b0010, 0x20), "data: R active raw=0x20\n");
        assert_eq!(done(0b1101, 0xD0), "data: L+1L+1R active raw=0xd0\n");
        assert_eq!(
            done(0, 0x10),
            "data: none (limiter saw nothing above -100 dBFS) raw=0x10\n"
        );
        let failed = "; restoring the registers failed, the bridge will write them again\n";
        assert_eq!(
            note(&Note::DataTest(DataTest::Done {
                active: 1,
                raw: 0x10,
                restored: false
            })),
            format!("data: L active raw=0x10{failed}")
        );
        assert_eq!(
            note(&Note::DataTest(DataTest::NotRead)),
            "data: not tested, a register was not read reliably, nothing written\n"
        );
        for (why, text) in [
            (Doubt::Transfers, "too many transfers failed"),
            (
                Doubt::Registers,
                "the amplifier was reset or muted during the test",
            ),
            (
                Doubt::Stream,
                "the stream stopped or changed during the test",
            ),
        ] {
            let not = |restored| note(&Note::DataTest(DataTest::NotTested { why, restored }));
            assert_eq!(not(true), format!("data: not tested, {text}\n"));
            assert_eq!(not(false), format!("data: not tested, {text}{failed}"));
        }
    }

    #[test]
    fn a_status_line_fits_its_buffer() {
        let mut v = view();
        let regs: Vec<(u8, u8)> = (0..Regs::CAPACITY as u8).map(|i| (i, 0xFF)).collect();
        v.amp.readings.start(Some(0x7C), &regs);
        v.amp.readings.record(0x7C, Some(0xFF));
        for (r, _) in &regs {
            v.amp.readings.record(*r, Some(0));
        }
        v.amp.accumulator = Read::Value(0xFF);
        v.amp.mute_test = true;
        v.reported = AmpState::Fault;
        v.led.amp = AmpState::Fault;
        v.error_line_low = None;
        v.volume = i16::MIN;
        v.uptime_ms = u64::MAX;
        v.i2c_failed = u32::MAX;
        v.recoveries = u32::MAX;
        v.dropped = u32::MAX;
        v.error_falls = u32::MAX;
        v.led.underruns = u32::MAX;
        v.led.overruns = u32::MAX;
        v.led.panics = u32::MAX;
        v.check_fails = u8::MAX;
        let line_check = Action::LineCheck {
            volume: 0,
            mute: false,
        };
        let mut b = Buf::<TEXT_BYTES>::new();
        // As the serial task does after a line cut by a stalled host.
        b.write_str("\n").unwrap();
        write_line(&v, Some(Event::Failed(line_check)), &mut b).unwrap();
        assert!(!b.truncated(), "{} bytes", b.as_bytes().len());
    }
}
