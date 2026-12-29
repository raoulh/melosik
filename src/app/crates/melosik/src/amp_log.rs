//! Tells the errors of the amplifier in the log, from the status lines of its bridge. Only the
//! log: nothing in the app acts on what is read here.

use std::io;
use std::path::PathBuf;
use std::time::Duration;

use futures_util::StreamExt;
use melosik_core::{AmpState, AmpStatus, StatusLines};
use melosik_hal::StatusPort;
use melosik_linux::serial::SerialPort;
use tokio::task::JoinSet;
use tokio::time::{Instant, sleep, timeout_at};

use crate::reopen::RETRY;
use crate::{Blocking, READ_TIMEOUT};

/// The same trouble is told at most this often: a counter can rise at every status line.
pub const AGAIN: Duration = Duration::from_secs(60);

/// The bridge writes a line a second; one that is stuck keeps its port open without a word.
pub const SILENCE: Duration = Duration::from_secs(10);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Entry {
    Warn(String),
    Info(String),
}

/// What happened since the last time it was told.
#[derive(Clone, Copy, Debug, Default)]
struct Tally {
    untold: u32,
    told: Option<Instant>,
}

impl Tally {
    fn add(&mut self, n: u32) {
        self.untold = self.untold.saturating_add(n);
    }

    /// How many to tell now, if any.
    fn due(&mut self, now: Instant) -> Option<u32> {
        let recent = self.told.is_some_and(|told| now - told < AGAIN);
        if self.untold == 0 || recent {
            return None;
        }
        self.told = Some(now);
        Some(std::mem::take(&mut self.untold))
    }
}

/// Decides what of the status lines is worth a line of the log.
#[derive(Debug, Default)]
pub struct AmpLog {
    /// Underruns, overruns, resets and failed I2C transfers of the last line.
    counters: Option<[u32; 4]>,
    risen: [Tally; 4],
    fault: Tally,
    missing: Tally,
    line_fell: Tally,
    amp_reset: Tally,
    i2c_event: Tally,
    /// The last of these events, which names the step that failed.
    i2c_step: String,
    /// `fault` or `missing`, kept across `off`: an amp that does not answer goes through it at
    /// each new try.
    trouble: Option<AmpState>,
    /// The log says the amp was not running, not yet that it runs again.
    told: bool,
}

impl AmpLog {
    /// At most one entry for a line, whatever it brings.
    pub fn read(&mut self, status: &AmpStatus, now: Instant) -> Option<Entry> {
        let before = self.trouble;
        self.enter(status);
        // An amp that is not there repeats its events at each try.
        if before != Some(AmpState::Missing) {
            self.count_event(status);
        }
        let absent = [before, self.trouble].contains(&Some(AmpState::Missing));
        self.count_counters(status, absent);

        let reasons = self.reasons(status, now);
        if !reasons.is_empty() {
            self.told |= status.state != AmpState::Ok || self.trouble.is_some();
            return Some(Entry::Warn(format!(
                "amplifier: {}; state {}, errors {}, error line {}",
                reasons.join(", "),
                status.state_word.get(..32).unwrap_or(status.state_word),
                status.errors,
                status.error_line,
            )));
        }
        let ok = status.state == AmpState::Ok && self.trouble.is_none();
        if ok && std::mem::take(&mut self.told) {
            return Some(Entry::Info("amplifier: ok again".into()));
        }
        None
    }

    fn enter(&mut self, status: &AmpStatus) {
        let state = match status.event {
            Some("fault") => AmpState::Fault,
            _ => status.state,
        };
        match state {
            AmpState::Ok => self.trouble = None,
            AmpState::Other => {}
            AmpState::Fault | AmpState::Missing => {
                if self.trouble.replace(state) != Some(state) {
                    match state {
                        AmpState::Fault => self.fault.add(1),
                        _ => self.missing.add(1),
                    }
                }
            }
        }
    }

    fn count_event(&mut self, status: &AmpStatus) {
        match status.event {
            Some("error line fell") => self.line_fell.add(1),
            Some("amplifier reset") => self.amp_reset.add(1),
            Some(event) if event.starts_with("I2C failed during ") => {
                self.i2c_event.add(1);
                self.i2c_step = event.to_owned();
            }
            _ => {}
        }
    }

    /// `absent`: looking for an amp that is not there fails an I2C transfer at each try.
    fn count_counters(&mut self, status: &AmpStatus, absent: bool) {
        let counters = [
            status.underruns,
            status.overruns,
            status.resets,
            status.i2c_failed,
        ];
        if let Some(last) = self.counters.replace(counters) {
            for (i, tally) in self.risen.iter_mut().enumerate() {
                if i != 3 || !absent {
                    // One that went down is that of a bridge that restarted.
                    tally.add(counters[i].saturating_sub(last[i]));
                }
            }
        }
    }

    fn reasons(&mut self, status: &AmpStatus, now: Instant) -> Vec<String> {
        let happened = [
            (&mut self.fault, "fault"),
            (&mut self.missing, "missing"),
            (&mut self.line_fell, "error line fell"),
            (&mut self.amp_reset, "amplifier reset"),
            (&mut self.i2c_event, self.i2c_step.as_str()),
        ];
        let mut reasons: Vec<_> = happened
            .into_iter()
            .filter_map(|(tally, text)| {
                Some(match tally.due(now)? {
                    1 => text.to_owned(),
                    n => format!("{text} ({n} times)"),
                })
            })
            .collect();
        let counted = [
            ("underruns", status.underruns),
            ("overruns", status.overruns),
            ("resets", status.resets),
            ("i2c-failed", status.i2c_failed),
        ];
        for (tally, (name, count)) in self.risen.iter_mut().zip(counted) {
            if let Some(gained) = tally.due(now) {
                reasons.push(format!("{name} {count} (+{gained})"));
            }
        }
        reasons
    }
}

pub type Opener = Box<dyn FnMut() -> io::Result<Box<dyn StatusPort>> + Send>;

/// Without a path nothing runs and nothing is opened.
pub fn start(tasks: &mut JoinSet<()>, path: Option<PathBuf>) {
    if let Some(path) = path {
        let name = format!("audio.status_port {}", path.display());
        let open: Opener = Box::new(move || Ok(Box::new(SerialPort::open(&path)?)));
        tasks.spawn(follow(name, open));
    }
}

/// What the log knows of the port.
#[derive(Default)]
struct Presence {
    /// The loss is in the log, the return is not yet.
    lost: bool,
    told: Option<Instant>,
}

impl Presence {
    fn gone(&mut self, name: &str, why: &str) {
        let now = Instant::now();
        // A bridge that restarts in a loop goes and comes back every few seconds.
        if self.lost || self.told.is_some_and(|told| now - told < AGAIN) {
            tracing::debug!("{name}: {why}");
            return;
        }
        self.lost = true;
        self.told = Some(now);
        tracing::warn!("{name}: {why}; tried again every {RETRY:?}");
    }

    fn here(&mut self, name: &str) {
        if std::mem::take(&mut self.lost) {
            tracing::info!("{name}: back");
        }
    }
}

/// Never ends. The device is opened on the blocking pool: a USB one may take seconds to answer.
async fn follow(name: String, open: Opener) {
    let mut open = Blocking::new(open, READ_TIMEOUT, |open| open());
    let mut log = AmpLog::default();
    let mut presence = Presence::default();
    loop {
        let why = match open.read().await {
            Ok(port) => {
                listen(port, &name, |status| {
                    presence.here(&name);
                    match log.read(status, Instant::now()) {
                        Some(Entry::Warn(text)) => tracing::warn!("{text}"),
                        Some(Entry::Info(text)) => tracing::info!("{text}"),
                        None => {}
                    }
                })
                .await
            }
            Err(e) => e.to_string(),
        };
        presence.gone(&name, &why);
        sleep(RETRY).await;
    }
}

/// Gives each status line to `each`, and returns why the port ended.
async fn listen(port: Box<dyn StatusPort>, name: &str, mut each: impl FnMut(&AmpStatus)) -> String {
    let mut lines = StatusLines::default();
    let mut chunks = port.chunks();
    // None once the silence is told.
    let mut silent_at = Some(Instant::now() + SILENCE);
    loop {
        let chunk = match silent_at {
            Some(at) => match timeout_at(at, chunks.next()).await {
                Ok(chunk) => chunk,
                Err(_) => {
                    silent_at = None;
                    tracing::warn!("{name}: open, but no status line for {SILENCE:?}");
                    continue;
                }
            },
            None => chunks.next().await,
        };
        match chunk {
            Some(Ok(bytes)) => lines.push(&bytes, |line| {
                if let Some(status) = AmpStatus::parse(line) {
                    if let Some(at) = &mut silent_at {
                        *at = Instant::now() + SILENCE;
                    }
                    each(&status);
                }
            }),
            Some(Err(e)) => return format!("lost: {e}"),
            None => return "lost: the port has closed".into(),
        }
    }
}

#[cfg(test)]
mod tests;
