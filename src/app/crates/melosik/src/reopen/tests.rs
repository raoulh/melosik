use std::io;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures_util::StreamExt;
use melosik_core::HalEvent;
use melosik_hal::InputSource;
use melosik_testkit::fake::FakeInput;
use tokio::time::Instant;

use super::*;

fn knob(delta: i32) -> Result<HalEvent, io::ErrorKind> {
    Ok(HalEvent::Knob { delta })
}

/// Opens from a list of results; past the end, the device stays missing.
fn opener(
    results: Vec<io::Result<Vec<Result<HalEvent, io::ErrorKind>>>>,
) -> (Opener, Arc<Mutex<u32>>) {
    let calls = Arc::new(Mutex::new(0));
    let counted = calls.clone();
    let mut results = results.into_iter();
    let open: Opener = Box::new(move || {
        *counted.lock().unwrap() += 1;
        let events = results
            .next()
            .unwrap_or_else(|| Err(io::ErrorKind::NotFound.into()))?;
        Ok(Box::new(FakeInput::new(events)) as Box<dyn InputSource>)
    });
    (open, calls)
}

#[tokio::test(start_paused = true)]
async fn a_source_that_ends_is_reopened_after_its_backoff() {
    let first = Box::new(FakeInput::new([knob(1)]));
    let (open, calls) = opener(vec![Err(io::ErrorKind::NotFound.into()), Ok(vec![knob(2)])]);
    let mut events = Box::new(Reopening::new("inputs.knob", Some(first), open)).events();
    let start = Instant::now();
    assert!(matches!(
        events.next().await,
        Some(Ok(HalEvent::Knob { delta: 1 }))
    ));
    assert!(matches!(
        events.next().await,
        Some(Ok(HalEvent::Knob { delta: 2 }))
    ));
    // 1 s, a failed open, then 2 s.
    assert_eq!(start.elapsed(), Duration::from_secs(3));
    assert_eq!(*calls.lock().unwrap(), 2);
}

#[tokio::test(start_paused = true)]
async fn the_backoff_doubles_up_to_its_cap_and_an_event_resets_it() {
    let first = Box::new(FakeInput::new([Err(io::ErrorKind::Other)]));
    let mut missing: Vec<_> = (0..7)
        .map(|_| Err(io::ErrorKind::NotFound.into()))
        .collect();
    missing.push(Ok(vec![knob(3)]));
    missing.push(Ok(vec![knob(4)]));
    let (open, calls) = opener(missing);
    let mut events = Box::new(Reopening::new("inputs.snooze", Some(first), open)).events();
    let start = Instant::now();
    assert!(matches!(
        events.next().await,
        Some(Ok(HalEvent::Knob { delta: 3 }))
    ));
    // 1 + 2 + 4 + 8 + 16 + 30 + 30 + 30.
    assert_eq!(start.elapsed(), Duration::from_secs(121));
    assert_eq!(*calls.lock().unwrap(), 8);
    let reset = Instant::now();
    assert!(matches!(
        events.next().await,
        Some(Ok(HalEvent::Knob { delta: 4 }))
    ));
    assert_eq!(reset.elapsed(), FIRST_RETRY);
}

#[tokio::test(start_paused = true)]
async fn a_device_missing_at_boot_is_opened_when_it_appears() {
    let (open, calls) = opener(vec![Err(io::ErrorKind::NotFound.into()), Ok(vec![knob(5)])]);
    let mut events = Box::new(Reopening::new("inputs.knob", None, open)).events();
    let start = Instant::now();
    assert!(matches!(
        events.next().await,
        Some(Ok(HalEvent::Knob { delta: 5 }))
    ));
    assert_eq!(start.elapsed(), Duration::from_secs(3));
    assert_eq!(*calls.lock().unwrap(), 2);
}

#[tokio::test(start_paused = true)]
async fn a_device_missing_at_boot_is_tried_on_the_backoff_schedule() {
    let (open, calls) = opener(vec![]);
    let mut events = Box::new(Reopening::new("inputs.knob", None, open)).events();
    let start = Instant::now();
    // Attempts at 1, 3, 7, 15, 31 and 61 s: 1, 2, 4, 8, 16, then the 30 s cap.
    for (at, attempts) in [
        (0.5, 0),
        (1.5, 1),
        (3.5, 2),
        (7.5, 3),
        (15.5, 4),
        (31.5, 5),
        (61.5, 6),
    ] {
        let checkpoint = start + Duration::from_secs_f64(at);
        assert!(
            tokio::time::timeout_at(checkpoint, events.next())
                .await
                .is_err()
        );
        assert_eq!(*calls.lock().unwrap(), attempts, "at {at} s");
    }
}
