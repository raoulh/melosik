//! The log output of the binary, `log` records of the libraries included.

use std::sync::atomic::{AtomicU32, AtomicU64, Ordering::Relaxed};
use std::time::{Duration, Instant};

use melosik_config::{Level, Log, LogFormat};
use tracing::{Event, Subscriber};
use tracing_subscriber::EnvFilter;
use tracing_subscriber::layer::{Context, Layer, SubscriberExt};
use tracing_subscriber::util::SubscriberInitExt;

/// The decoders log each bad packet at `warn` or `error`: at the usual levels a corrupt radio
/// would fill the log for as long as it plays, and the engine already reports it once.
const DECODERS_OFF: &str = "symphonia=off";

/// Records taken from the libraries in one second; the rest is dropped.
pub const LIBRARY_RECORDS: u32 = 10;

/// Installs the global subscriber.
pub fn init(log: &Log) {
    let builder = tracing_subscriber::fmt().with_env_filter(EnvFilter::new(filter(log)));
    let budget = Budget::new(Instant::now);
    match log.format {
        LogFormat::Text => builder.finish().with(budget).init(),
        LogFormat::Json => builder.json().finish().with(budget).init(),
    }
}

/// The filter directives of the config. The decoders are off unless the level is a debugging
/// one or `log.filter` names them.
fn filter(log: &Log) -> String {
    match log.filter.as_deref().filter(|f| !f.trim().is_empty()) {
        // First: a later directive on the same target wins.
        Some(filter) => format!("{DECODERS_OFF},{filter}"),
        None => match log.level {
            Level::Debug | Level::Trace => log.level.as_str().to_owned(),
            _ => format!("{},{DECODERS_OFF}", log.level.as_str()),
        },
    }
}

/// Drops the records of the `log` crate past [`LIBRARY_RECORDS`] a second. The decoders write
/// them on the audio thread, one per bad packet: without a lock, and before any formatting.
struct Budget<C> {
    now: C,
    start: Instant,
    second: AtomicU64,
    taken: AtomicU32,
}

impl<C: Fn() -> Instant> Budget<C> {
    fn new(now: C) -> Self {
        Self {
            start: now(),
            now,
            second: AtomicU64::new(0),
            taken: AtomicU32::new(0),
        }
    }

    /// Two threads crossing a second together may let a few more through.
    fn take(&self) -> bool {
        let since: Duration = (self.now)().saturating_duration_since(self.start);
        if self.second.swap(since.as_secs(), Relaxed) != since.as_secs() {
            self.taken.store(0, Relaxed);
        }
        self.taken.fetch_add(1, Relaxed) < LIBRARY_RECORDS
    }
}

impl<S: Subscriber, C: Fn() -> Instant + 'static> Layer<S> for Budget<C> {
    fn event_enabled(&self, event: &Event<'_>, _: Context<'_, S>) -> bool {
        // The target tracing-log gives to every record it forwards.
        event.metadata().target() != "log" || self.take()
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    fn log(level: Level, filter: Option<&str>) -> Log {
        Log {
            level,
            filter: filter.map(Into::into),
            ..Log::default()
        }
    }

    #[test]
    fn the_decoders_are_silent_unless_debugging_or_named() {
        assert_eq!(filter(&log(Level::Info, None)), "info,symphonia=off");
        assert_eq!(filter(&log(Level::Error, None)), "error,symphonia=off");
        assert_eq!(filter(&log(Level::Debug, None)), "debug");
        assert_eq!(filter(&log(Level::Trace, None)), "trace");
        assert_eq!(
            filter(&log(Level::Info, Some("warn,symphonia=warn"))),
            "symphonia=off,warn,symphonia=warn"
        );
        assert_eq!(filter(&log(Level::Info, Some(" "))), "info,symphonia=off");
    }

    #[test]
    fn the_budget_is_given_again_each_second() {
        let start = Instant::now();
        let at = Cell::new(start);
        let budget = Budget::new(|| at.get());
        let taken = || (0..1000).filter(|_| budget.take()).count();
        assert_eq!(taken(), LIBRARY_RECORDS as usize);
        at.set(start + Duration::from_millis(999));
        assert_eq!(taken(), 0);
        at.set(start + Duration::from_secs(1));
        assert_eq!(taken(), LIBRARY_RECORDS as usize);
    }
}
