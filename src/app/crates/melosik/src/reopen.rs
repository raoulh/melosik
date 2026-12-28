//! An input device that goes away (USB unplugged, ENODEV) or is missing at boot is opened
//! again at a fixed interval.

use std::io;
use std::time::Duration;

use futures_util::StreamExt;
use melosik_core::HalEvent;
use melosik_hal::{EventStream, InputSource};
use tokio::time::{Instant, sleep, timeout_at};

/// Fixed: a backoff would leave a device that came back unheard, an alarm's Snooze included.
pub const RETRY: Duration = Duration::from_secs(2);

pub type Opener = Box<dyn FnMut() -> io::Result<Box<dyn InputSource>> + Send>;

pub struct Reopening {
    name: String,
    first: Option<Box<dyn InputSource>>,
    open: Opener,
}

impl Reopening {
    /// With no `first` source, the first open is tried after [`RETRY`].
    pub fn new(name: impl Into<String>, first: Option<Box<dyn InputSource>>, open: Opener) -> Self {
        Self {
            name: name.into(),
            first,
            open,
        }
    }
}

struct State {
    name: String,
    events: Option<EventStream>,
    open: Opener,
    /// The loss is reported and the return is not yet.
    lost: bool,
    /// When a reopened source that has said nothing is taken to be back.
    settled: Option<Instant>,
}

impl State {
    fn back(&mut self) {
        self.settled = None;
        if std::mem::take(&mut self.lost) {
            tracing::info!("{}: back", self.name);
        }
    }
}

impl InputSource for Reopening {
    fn events(self: Box<Self>) -> EventStream {
        let Self { name, first, open } = *self;
        let state = State {
            name,
            // A device missing at boot is already reported by the caller.
            lost: first.is_none(),
            events: first.map(|f| f.events()),
            open,
            settled: None,
        };
        Box::pin(futures_util::stream::unfold(state, next))
    }
}

/// Never ends. A source that opens and fails at once is not reported as back, so that it
/// cannot fill the log.
async fn next(mut s: State) -> Option<(io::Result<HalEvent>, State)> {
    loop {
        if let Some(events) = s.events.as_mut() {
            let item = match s.settled {
                Some(at) => match timeout_at(at, events.next()).await {
                    Ok(item) => item,
                    Err(_) => {
                        s.back();
                        continue;
                    }
                },
                None => events.next().await,
            };
            match item {
                Some(Ok(event)) => {
                    s.back();
                    return Some((Ok(event), s));
                }
                Some(Err(e)) if !s.lost => tracing::warn!("{}: lost: {e}", s.name),
                None if !s.lost => tracing::warn!("{}: ended", s.name),
                Some(Err(e)) => tracing::debug!("{}: lost again: {e}", s.name),
                None => tracing::debug!("{}: ended again", s.name),
            }
            s.lost = true;
            s.settled = None;
            s.events = None;
        }
        sleep(RETRY).await;
        match (s.open)() {
            Ok(source) => {
                s.events = Some(source.events());
                s.settled = Some(Instant::now() + RETRY);
            }
            Err(e) => tracing::debug!("{}: still missing: {e}", s.name),
        }
    }
}

#[cfg(test)]
mod tests;
