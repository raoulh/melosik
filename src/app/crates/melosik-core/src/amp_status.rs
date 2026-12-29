//! The status lines an amplifier bridge writes on its serial port, format in
//! `src/bridge/README.md`, "Diagnostics".

/// The bridge never writes a longer line: past this, what comes is not its text.
pub const STATUS_LINE_MAX: usize = 2048;

/// Cuts the bytes of a port into lines, without ever holding more than [`STATUS_LINE_MAX`].
#[derive(Debug, Default)]
pub struct StatusLines {
    line: Vec<u8>,
    /// The line got too long: what remains of it is dropped too.
    too_long: bool,
}

impl StatusLines {
    /// Gives each line that ends in `bytes` to `each`, without its end. A line that is not text
    /// is dropped.
    pub fn push(&mut self, bytes: &[u8], mut each: impl FnMut(&str)) {
        for &byte in bytes {
            if byte == b'\n' || byte == b'\r' {
                if !self.too_long
                    && !self.line.is_empty()
                    && let Ok(line) = std::str::from_utf8(&self.line)
                {
                    each(line);
                }
                self.line.clear();
                self.too_long = false;
            } else if self.line.len() < STATUS_LINE_MAX {
                self.line.push(byte);
            } else {
                self.too_long = true;
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AmpState {
    Ok,
    Fault,
    Missing,
    /// `off`, which every start and stop goes through, or a word of a later firmware: neither
    /// good nor bad news.
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AmpStatus<'a> {
    /// Only on a line sent at once, at a change.
    pub event: Option<&'a str>,
    pub state: AmpState,
    /// The state as the bridge wrote it, whatever its length.
    pub state_word: &'a str,
    /// The error register and its bits in words.
    pub errors: &'a str,
    pub error_line: &'a str,
    pub underruns: u32,
    pub overruns: u32,
    pub resets: u32,
    pub i2c_failed: u32,
}

impl<'a> AmpStatus<'a> {
    /// `None` when the line is not a whole status line: an answer to a command, a line cut at
    /// either end, or two lines joined by lost bytes.
    pub fn parse(line: &'a str) -> Option<Self> {
        // Its words end up in the log, where a control character has no place.
        if !line.starts_with("t=") || !line.bytes().all(|b| matches!(b, b' '..=b'~')) {
            return None;
        }
        if repeats_a_key(line) {
            return None;
        }
        let uptime = field(line, "t")?;
        let (seconds, millis) = uptime.split_once('.')?;
        if !digits(seconds) || !digits(millis) {
            return None;
        }
        // The last field: without it the line was cut.
        if fields(line).last()?.0 != "version" || field(line, "version")?.is_empty() {
            return None;
        }
        let state_word = field(line, "state")?;
        Some(Self {
            event: field(line, "event"),
            state: match state_word {
                "ok" => AmpState::Ok,
                "fault" => AmpState::Fault,
                "missing" => AmpState::Missing,
                _ => AmpState::Other,
            },
            state_word,
            errors: field(line, "errors")?,
            error_line: field(line, "error-line")?,
            underruns: count(line, "underruns")?,
            overruns: count(line, "overruns")?,
            resets: count(line, "resets")?,
            i2c_failed: count(line, "i2c-failed")?,
        })
    }
}

/// A line that lost its end is joined to the next one.
fn repeats_a_key(line: &str) -> bool {
    fields(line)
        .enumerate()
        .any(|(at, (key, _))| fields(line).take(at).any(|(earlier, _)| earlier == key))
}

fn digits(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

fn count(line: &str, key: &str) -> Option<u32> {
    field(line, key)?.parse().ok()
}

fn field<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    fields(line)
        .find(|(k, _)| *k == key)
        .map(|(_, value)| value)
}

/// Values hold spaces and even `=` (`regs=[0x35=0x08 ok, …]`): a field starts at a word in
/// lower case followed by `=`.
fn fields(line: &str) -> impl Iterator<Item = (&str, &str)> {
    let mut rest = Some(line);
    std::iter::from_fn(move || {
        let text = rest?;
        let (key, after) = text.split_once('=')?;
        let next = after
            .match_indices(' ')
            .map(|(at, _)| at)
            .find(|at| starts_a_field(&after[at + 1..]));
        let value = match next {
            Some(at) => {
                rest = Some(&after[at + 1..]);
                &after[..at]
            }
            None => {
                rest = None;
                after
            }
        };
        Some((key, value))
    })
}

fn starts_a_field(text: &str) -> bool {
    text.split_once('=').is_some_and(|(key, _)| {
        key.starts_with(|c: char| c.is_ascii_lowercase())
            && key
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The example of the README of the bridge.
    const HEALTHY: &str = "t=12.345 amp=MA12070P@0x20 state=ok led=green: playing error-line=high error-falls=0 booster=on enable=on mute-line=released clocks=running errors=0x00 (no error) accumulated=0x04 (bit 2 PLL error) regs=[0x35=0x08 ok, 0x36=0x81 ok, 0x40=0x36 ok, 0x41=0x00 ok] rate=48000 format=24-bit volume=-30.00dB mute=no underruns=0 overruns=0 resets=0 i2c-failed=0 i2c-recoveries=0 failed-checks=0 dropped=0 version=0.1.0+59f99536522d.grb";

    fn lines_of(chunks: &[&[u8]]) -> Vec<String> {
        let mut lines = StatusLines::default();
        let mut got = Vec::new();
        for chunk in chunks {
            lines.push(chunk, |line| got.push(line.to_owned()));
        }
        got
    }

    #[test]
    fn a_healthy_line_is_read() {
        assert_eq!(
            AmpStatus::parse(HEALTHY),
            Some(AmpStatus {
                event: None,
                state: AmpState::Ok,
                state_word: "ok",
                errors: "0x00 (no error)",
                error_line: "high",
                underruns: 0,
                overruns: 0,
                resets: 0,
                i2c_failed: 0,
            })
        );
    }

    #[test]
    fn each_field_is_read_from_its_own_key() {
        let line = HEALTHY
            .replace("state=ok", "state=fault")
            .replace(
                "led=green: playing",
                "led=red: amplifier reports an error, error line low",
            )
            .replace("error-line=high", "error-line=low")
            .replace(
                "errors=0x00 (no error)",
                "errors=0x09 (bit 0 flying capacitor over-voltage, bit 3 undervoltage)",
            )
            .replace("underruns=0", "underruns=11")
            .replace("overruns=0", "overruns=12")
            .replace(" resets=0", " resets=13")
            .replace("i2c-failed=0", "i2c-failed=14");
        assert_eq!(
            AmpStatus::parse(&line),
            Some(AmpStatus {
                event: None,
                state: AmpState::Fault,
                state_word: "fault",
                errors: "0x09 (bit 0 flying capacitor over-voltage, bit 3 undervoltage)",
                error_line: "low",
                underruns: 11,
                overruns: 12,
                resets: 13,
                i2c_failed: 14,
            })
        );
    }

    #[test]
    fn the_event_keeps_its_spaces() {
        for event in [
            "starting",
            "fault",
            "error line fell",
            "amplifier reset",
            "I2C failed during error-line check",
            "rate 44100",
        ] {
            let line = HEALTHY.replace(" amp=", &format!(" event={event} amp="));
            assert_eq!(AmpStatus::parse(&line).unwrap().event, Some(event));
        }
    }

    #[test]
    fn the_states_are_read_and_an_unknown_one_is_no_news() {
        for (word, state) in [
            ("ok", AmpState::Ok),
            ("fault", AmpState::Fault),
            ("missing", AmpState::Missing),
            ("off", AmpState::Other),
            ("resting", AmpState::Other),
        ] {
            let line = HEALTHY.replace("state=ok", &format!("state={word}"));
            let status = AmpStatus::parse(&line).unwrap();
            assert_eq!((status.state, status.state_word), (state, word));
        }
    }

    #[test]
    fn unknown_fields_are_ignored() {
        let line = HEALTHY
            .replace(" amp=", " temperature=41 C amp=")
            .replace(" version=", " fan2=on version=");
        assert_eq!(AmpStatus::parse(&line), AmpStatus::parse(HEALTHY));
    }

    #[test]
    fn a_line_cut_anywhere_is_dropped() {
        let version = HEALTHY.find("version=").unwrap() + "version=".len();
        for end in 0..=version {
            assert_eq!(AmpStatus::parse(&HEALTHY[..end]), None, "{end}");
        }
        for start in 1..HEALTHY.len() {
            assert_eq!(AmpStatus::parse(&HEALTHY[start..]), None, "{start}");
        }
    }

    #[test]
    fn two_joined_lines_are_dropped() {
        for cut in [20, 60, 200, HEALTHY.len()] {
            let joined = format!("{}{HEALTHY}", &HEALTHY[..cut]);
            assert_eq!(AmpStatus::parse(&joined), None, "{cut}");
        }
        assert_eq!(AmpStatus::parse(&format!("{HEALTHY} {HEALTHY}")), None);
        let twice = HEALTHY.replace(" amp=", " event=fault event=found amp=");
        assert_eq!(AmpStatus::parse(&twice), None);
    }

    #[test]
    fn the_other_lines_of_the_port_are_dropped() {
        for line in [
            "",
            "dump 0x00=0x3d 0x01=0x3c 0x02=0x32 0x03=0x5a",
            "cleared accumulated=0x00 (no error)",
            "not cleared: the amplifier is off",
            "refused: unknown command",
            "bootsel: restarting",
        ] {
            assert_eq!(AmpStatus::parse(line), None, "{line}");
        }
    }

    #[test]
    fn a_line_with_a_bad_number_or_a_control_character_is_dropped() {
        for (from, to) in [
            ("t=12.345", "t=12"),
            ("t=12.345", "t=.345"),
            ("t=12.345", "t=12.x"),
            ("underruns=0", "underruns=-1"),
            ("overruns=0", "overruns=4294967296"),
            (" resets=0", " resets="),
            ("i2c-failed=0", "i2c-failed=some"),
            ("no error", "no\u{1b}[31m error"),
            ("no error", "no érror"),
        ] {
            assert_eq!(AmpStatus::parse(&HEALTHY.replace(from, to)), None, "{to:?}");
        }
    }

    #[test]
    fn lines_are_cut_at_their_end_whatever_the_chunks() {
        assert_eq!(lines_of(&[b"a\nbc", b"d\n", b"\n\r\ne"]), ["a", "bcd"]);
    }

    #[test]
    fn a_line_that_is_not_text_is_dropped_alone() {
        assert_eq!(lines_of(&[b"\xff\xfe\nb\n"]), ["b"]);
    }

    #[test]
    fn a_line_without_end_is_bounded_and_dropped() {
        let longest = "x".repeat(STATUS_LINE_MAX);
        assert_eq!(lines_of(&[longest.as_bytes(), b"\n"]), [longest.as_str()]);
        let mut lines = StatusLines::default();
        for _ in 0..100 {
            lines.push(longest.as_bytes(), |_| panic!("no line ended"));
        }
        assert_eq!(lines.line.len(), STATUS_LINE_MAX);
        let mut got = Vec::new();
        lines.push(b"tail\nnext\n", |line| got.push(line.to_owned()));
        assert_eq!(got, ["next"]);
    }
}
