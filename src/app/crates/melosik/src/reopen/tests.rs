use std::io;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures_util::StreamExt;
use melosik_core::HalEvent;
use melosik_hal::{EventStream, InputSource};
use melosik_testkit::fake::FakeInput;
use tokio::time::Instant;
use tracing_subscriber::fmt::MakeWriter;

use super::*;

type Script = Vec<Result<HalEvent, io::ErrorKind>>;

fn knob(delta: i32) -> Result<HalEvent, io::ErrorKind> {
    Ok(HalEvent::Knob { delta })
}

fn missing() -> io::Result<Script> {
    Err(io::ErrorKind::NotFound.into())
}

fn failing() -> Box<dyn InputSource> {
    Box::new(FakeInput::new([Err(io::ErrorKind::Other)]))
}

/// Opens from a list of results; past the end, the device stays missing.
fn opener(results: Vec<io::Result<Script>>) -> (Opener, Arc<Mutex<u32>>) {
    let calls = Arc::new(Mutex::new(0));
    let counted = calls.clone();
    let mut results = results.into_iter();
    let open: Opener = Box::new(move || {
        *counted.lock().unwrap() += 1;
        let events = results.next().unwrap_or_else(missing)?;
        Ok(Box::new(FakeInput::new(events)) as Box<dyn InputSource>)
    });
    (open, calls)
}

/// A source that says nothing until `life` has passed, then fails.
struct Quiet {
    life: Duration,
}

impl InputSource for Quiet {
    fn events(self: Box<Self>) -> EventStream {
        let life = self.life;
        Box::pin(futures_util::stream::once(async move {
            tokio::time::sleep(life).await;
            Err(io::ErrorKind::Other.into())
        }))
    }
}

#[derive(Clone, Default)]
struct Log(Arc<Mutex<Vec<u8>>>);

impl Log {
    /// Captures what is logged at `INFO` and above on this thread.
    fn capture() -> (Self, tracing::subscriber::DefaultGuard) {
        let log = Self::default();
        let subscriber = tracing_subscriber::fmt()
            .with_writer(log.clone())
            .with_ansi(false)
            .finish();
        (log, tracing::subscriber::set_default(subscriber))
    }

    fn lines(&self) -> Vec<String> {
        let text = String::from_utf8(self.0.lock().unwrap().clone()).unwrap();
        text.lines().map(str::to_owned).collect()
    }
}

impl io::Write for Log {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl<'a> MakeWriter<'a> for Log {
    type Writer = Self;

    fn make_writer(&'a self) -> Self {
        self.clone()
    }
}

/// Reads for `time`, during which no event is expected.
async fn quiet_for(events: &mut EventStream, time: Duration) {
    assert!(tokio::time::timeout(time, events.next()).await.is_err());
}

#[tokio::test(start_paused = true)]
async fn a_source_that_ends_is_reopened_after_the_retry_delay() {
    let first = Box::new(FakeInput::new([knob(1)]));
    let (open, calls) = opener(vec![missing(), Ok(vec![knob(2)])]);
    let mut events = Box::new(Reopening::new("inputs.knob", Some(first), open)).events();
    let start = Instant::now();
    for expected in [1, 2] {
        assert!(matches!(
            events.next().await,
            Some(Ok(HalEvent::Knob { delta })) if delta == expected
        ));
    }
    assert_eq!(start.elapsed(), 2 * RETRY);
    assert_eq!(*calls.lock().unwrap(), 2);
}

#[tokio::test(start_paused = true)]
async fn a_device_away_for_ten_minutes_is_read_within_the_retry_delay() {
    let back_at = Instant::now() + Duration::from_millis(600_100);
    let open: Opener = Box::new(move || {
        if Instant::now() < back_at {
            return Err(io::ErrorKind::NotFound.into());
        }
        Ok(Box::new(FakeInput::new([knob(3)])) as Box<dyn InputSource>)
    });
    let mut events = Box::new(Reopening::new("inputs.snooze", Some(failing()), open)).events();
    assert!(matches!(
        events.next().await,
        Some(Ok(HalEvent::Knob { delta: 3 }))
    ));
    assert!(back_at.elapsed() <= RETRY);
}

#[tokio::test(start_paused = true)]
async fn a_device_lost_again_without_an_event_is_read_again_within_the_retry_delay() {
    let (log, _guard) = Log::capture();
    let life = 3 * RETRY;
    let opened = Arc::new(Mutex::new(Vec::new()));
    let times = opened.clone();
    let open: Opener = Box::new(move || {
        times.lock().unwrap().push(Instant::now());
        Ok(Box::new(Quiet { life }) as Box<dyn InputSource>)
    });
    let first = Box::new(Quiet { life });
    let mut events = Box::new(Reopening::new("inputs.snooze", Some(first), open)).events();
    let start = Instant::now();
    quiet_for(&mut events, 5 * (life + RETRY) + life / 2).await;
    let expected: Vec<_> = (1..=5).map(|i| start + i * (life + RETRY)).collect();
    assert_eq!(*opened.lock().unwrap(), expected);
    let lines = log.lines();
    assert_eq!(lines.len(), 10, "{lines:?}");
    for pair in lines.chunks(2) {
        assert!(pair[0].contains("inputs.snooze: lost"), "{lines:?}");
        assert!(pair[1].contains("inputs.snooze: back"), "{lines:?}");
    }
}

#[tokio::test(start_paused = true)]
async fn a_device_that_fails_at_once_is_neither_hammered_nor_logged_again() {
    let (log, _guard) = Log::capture();
    let calls = Arc::new(Mutex::new(0));
    let counted = calls.clone();
    let open: Opener = Box::new(move || {
        *counted.lock().unwrap() += 1;
        Ok(failing())
    });
    let mut events = Box::new(Reopening::new("inputs.knob", Some(failing()), open)).events();
    quiet_for(&mut events, Duration::from_secs(601)).await;
    assert_eq!(*calls.lock().unwrap(), 300);
    let lines = log.lines();
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(lines[0].contains("inputs.knob: lost"), "{lines:?}");
}

#[tokio::test(start_paused = true)]
async fn the_event_that_follows_a_return_is_delivered_once() {
    let (log, _guard) = Log::capture();
    let (open, _calls) = opener(vec![Ok(vec![knob(4)])]);
    let mut events = Box::new(Reopening::new("inputs.knob", Some(failing()), open)).events();
    assert!(matches!(
        events.next().await,
        Some(Ok(HalEvent::Knob { delta: 4 }))
    ));
    let lines = log.lines();
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert!(lines[1].contains("inputs.knob: back"), "{lines:?}");
    quiet_for(&mut events, Duration::from_secs(600)).await;
}

#[tokio::test(start_paused = true)]
async fn a_device_missing_at_boot_is_opened_when_it_appears() {
    let (log, _guard) = Log::capture();
    let (open, calls) = opener(vec![missing(), Ok(vec![knob(5)])]);
    let mut events = Box::new(Reopening::new("inputs.knob", None, open)).events();
    let start = Instant::now();
    assert!(matches!(
        events.next().await,
        Some(Ok(HalEvent::Knob { delta: 5 }))
    ));
    assert_eq!(start.elapsed(), 2 * RETRY);
    assert_eq!(*calls.lock().unwrap(), 2);
    let lines = log.lines();
    assert_eq!(lines.len(), 1, "{lines:?}");
}

#[tokio::test(start_paused = true)]
async fn a_device_never_there_is_tried_once_per_retry_delay() {
    let (log, _guard) = Log::capture();
    let (open, calls) = opener(vec![]);
    let mut events = Box::new(Reopening::new("inputs.knob", None, open)).events();
    quiet_for(&mut events, Duration::from_secs(601)).await;
    assert_eq!(*calls.lock().unwrap(), 300);
    assert!(log.lines().is_empty());
}
