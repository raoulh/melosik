//! An input device that goes away (USB unplugged, ENODEV) or is missing at boot is opened
//! again, with a backoff.

use std::io;
use std::time::Duration;

use futures_util::StreamExt;
use melosik_core::HalEvent;
use melosik_hal::{EventStream, InputSource};

pub const FIRST_RETRY: Duration = Duration::from_secs(1);
pub const LAST_RETRY: Duration = Duration::from_secs(30);

pub type Opener = Box<dyn FnMut() -> io::Result<Box<dyn InputSource>> + Send>;

pub struct Reopening {
    name: String,
    first: Option<Box<dyn InputSource>>,
    open: Opener,
}

impl Reopening {
    /// With no `first` source, the first open is tried after the first backoff delay.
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
    retry: Duration,
}

impl InputSource for Reopening {
    fn events(self: Box<Self>) -> EventStream {
        let Self { name, first, open } = *self;
        let state = State {
            name,
            events: first.map(|f| f.events()),
            open,
            retry: FIRST_RETRY,
        };
        Box::pin(futures_util::stream::unfold(state, next))
    }
}

/// Never ends. The backoff doubles at each try and is reset only by an event, so that a device
/// that opens and fails at once is not reopened every second.
async fn next(mut s: State) -> Option<(io::Result<HalEvent>, State)> {
    loop {
        if let Some(events) = s.events.as_mut() {
            match events.next().await {
                Some(Ok(event)) => {
                    s.retry = FIRST_RETRY;
                    return Some((Ok(event), s));
                }
                Some(Err(e)) => tracing::warn!("{}: lost: {e}", s.name),
                None => tracing::warn!("{}: ended", s.name),
            }
            s.events = None;
        }
        tokio::time::sleep(s.retry).await;
        s.retry = (s.retry * 2).min(LAST_RETRY);
        match (s.open)() {
            Ok(source) => {
                tracing::info!("{}: reopened", s.name);
                s.events = Some(source.events());
            }
            Err(e) => tracing::debug!("{}: still missing: {e}", s.name),
        }
    }
}

#[cfg(test)]
mod tests;
