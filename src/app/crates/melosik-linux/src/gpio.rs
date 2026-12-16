use std::future::Future;
use std::io;
use std::path::PathBuf;
use std::time::Duration;

use futures_util::stream;
use gpiocdev::Request;
use gpiocdev::line::{EdgeDetection, EdgeKind, EventClock, Value};
use gpiocdev::tokio::AsyncRequest;
use melosik_core::{ButtonId, HalEvent};
use melosik_hal::{Debouncer, EventStream, InputSource, QuadratureDecoder};
use tokio::time::{Instant, timeout_at};

#[derive(Clone, Debug, PartialEq)]
pub enum Line {
    Offset(u32),
    Name(String),
}

/// A level change of one line, already inverted by the kernel for an active-low line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Edge {
    pub offset: u32,
    pub active: bool,
    /// When the kernel saw it, which may be well before it is read.
    pub at: Instant,
}

pub trait EdgeSource: Send + 'static {
    fn next_edge(&mut self) -> impl Future<Output = io::Result<Edge>> + Send + '_;
}

/// A push button on one line, debounced in the app so that the period is configurable on any
/// kernel.
pub struct GpioButton<S> {
    source: S,
    id: ButtonId,
    raw: bool,
    debouncer: Debouncer,
    /// An edge read after the deadline it should have come after.
    later: Option<Edge>,
}

impl<S: EdgeSource> GpioButton<S> {
    pub fn new(source: S, id: ButtonId, pressed: bool, debounce: Duration) -> Self {
        Self {
            source,
            id,
            raw: pressed,
            debouncer: Debouncer::new(debounce, pressed, Instant::now().into_std()),
            later: None,
        }
    }

    async fn next(&mut self) -> io::Result<HalEvent> {
        loop {
            let deadline = self.debouncer.deadline().map(Instant::from_std);
            let edge = match (self.later.take(), deadline) {
                (Some(edge), _) => Some(edge),
                (None, Some(deadline)) => timeout_at(deadline, self.source.next_edge())
                    .await
                    .ok()
                    .transpose()?,
                (None, None) => Some(self.source.next_edge().await?),
            };
            // Edges read late keep their kernel time: the level they ended had held until the
            // deadline, which must be settled first.
            let (level, at) = match (edge, deadline) {
                (Some(edge), Some(deadline)) if edge.at >= deadline => {
                    self.later = Some(edge);
                    (self.raw, deadline)
                }
                (Some(edge), _) => (edge.active, edge.at),
                (None, deadline) => (self.raw, deadline.unwrap_or_else(Instant::now)),
            };
            self.raw = level;
            if let Some(pressed) = self.debouncer.update(level, at.into_std()) {
                return Ok(HalEvent::Button {
                    id: self.id,
                    pressed,
                });
            }
        }
    }
}

/// A quadrature encoder on two lines. Not debounced: the decoder state table already ignores a
/// bounce, which only goes back and forth between two adjacent states.
pub struct GpioKnob<S> {
    source: S,
    line_a: u32,
    a: bool,
    b: bool,
    decoder: QuadratureDecoder,
}

impl<S: EdgeSource> GpioKnob<S> {
    pub fn new(source: S, line_a: u32, (a, b): (bool, bool), steps_per_notch: u32) -> Self {
        Self {
            source,
            line_a,
            a,
            b,
            decoder: QuadratureDecoder::new(steps_per_notch, a, b),
        }
    }

    async fn next(&mut self) -> io::Result<HalEvent> {
        loop {
            let edge = self.source.next_edge().await?;
            if edge.offset == self.line_a {
                self.a = edge.active;
            } else {
                self.b = edge.active;
            }
            let delta = self.decoder.update(self.a, self.b);
            if delta != 0 {
                return Ok(HalEvent::Knob { delta });
            }
        }
    }
}

/// The stream ends after the first error: the line is gone and the caller disables the control.
macro_rules! edge_stream {
    ($input:expr) => {
        Box::pin(stream::unfold(Some($input), |state| async move {
            let mut input = state?;
            match input.next().await {
                Ok(event) => Some((Ok(event), Some(input))),
                Err(e) => Some((Err(e), None)),
            }
        }))
    };
}

impl<S: EdgeSource> InputSource for GpioButton<S> {
    fn events(self: Box<Self>) -> EventStream {
        edge_stream!(*self)
    }
}

impl<S: EdgeSource> InputSource for GpioKnob<S> {
    fn events(self: Box<Self>) -> EventStream {
        edge_stream!(*self)
    }
}

/// Edges of requested lines through the GPIO character device.
pub struct LineEdges {
    request: AsyncRequest,
}

impl EdgeSource for LineEdges {
    async fn next_edge(&mut self) -> io::Result<Edge> {
        let event = self
            .request
            .read_edge_event()
            .await
            .map_err(io::Error::other)?;
        Ok(Edge {
            offset: event.offset,
            active: event.kind == EdgeKind::Rising,
            at: kernel_time(event.timestamp_ns),
        })
    }
}

/// Maps a CLOCK_MONOTONIC timestamp to an `Instant`, which runs on the same clock on Linux but
/// cannot be built from one.
fn kernel_time(timestamp_ns: u64) -> Instant {
    let now = rustix::time::clock_gettime(rustix::time::ClockId::Monotonic);
    let now_ns = u64::try_from(now.tv_sec).unwrap_or(0) * 1_000_000_000
        + u64::try_from(now.tv_nsec).unwrap_or(0);
    let age = Duration::from_nanos(now_ns.saturating_sub(timestamp_ns));
    let now = Instant::now();
    now.checked_sub(age).unwrap_or(now)
}

pub struct Lines {
    pub edges: LineEdges,
    pub offsets: Vec<u32>,
    /// Active level of each line at request time.
    pub levels: Vec<bool>,
}

/// Requests lines as inputs with edge detection; needs a tokio runtime with IO enabled.
/// `chip` is a path or a chip name or label; without it, lines must be names.
pub fn request(chip: Option<&str>, lines: &[Line], active_low: bool) -> io::Result<Lines> {
    let mut path = chip.map(chip_path).transpose()?;
    let mut offsets = Vec::with_capacity(lines.len());
    for line in lines {
        let (found, offset) = locate(path.as_ref(), line)?;
        if path.as_ref().is_some_and(|p| *p != found) {
            return Err(invalid(format!("lines {lines:?} are not on one chip")));
        }
        path = Some(found);
        offsets.push(offset);
    }
    let path = path.ok_or_else(|| invalid("no line".into()))?;
    let mut builder = Request::builder();
    builder
        .on_chip(path)
        .with_consumer("melosik")
        .with_lines(&offsets)
        .as_input()
        .with_edge_detection(EdgeDetection::BothEdges)
        .with_event_clock(EventClock::Monotonic);
    if active_low {
        builder.as_active_low();
    }
    let request = builder.request().map_err(io::Error::other)?;
    let levels = offsets
        .iter()
        .map(|&o| request.value(o).map(|v| v == Value::Active))
        .collect::<Result<_, _>>()
        .map_err(io::Error::other)?;
    Ok(Lines {
        edges: LineEdges {
            request: AsyncRequest::new(request),
        },
        offsets,
        levels,
    })
}

fn locate(chip: Option<&PathBuf>, line: &Line) -> io::Result<(PathBuf, u32)> {
    match (chip, line) {
        (Some(chip), Line::Offset(offset)) => Ok((chip.clone(), *offset)),
        (None, Line::Offset(offset)) => Err(invalid(format!("line {offset} needs a chip"))),
        (_, Line::Name(name)) => gpiocdev::find_named_line(name)
            .map(|found| (found.chip, found.info.offset))
            .ok_or_else(|| not_found(format!("no GPIO line named {name:?}"))),
    }
}

fn chip_path(chip: &str) -> io::Result<PathBuf> {
    if chip.starts_with('/') {
        return Ok(chip.into());
    }
    for path in gpiocdev::chip::chips().unwrap_or_default() {
        let info = gpiocdev::Chip::from_path(&path).and_then(|c| c.info());
        if info.is_ok_and(|i| i.name == chip || i.label == chip) {
            return Ok(path);
        }
    }
    Err(not_found(format!("no GPIO chip named {chip:?}")))
}

fn invalid(message: String) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message)
}

fn not_found(message: String) -> io::Error {
    io::Error::new(io::ErrorKind::NotFound, message)
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::RecvTimeoutError;

    use futures_util::StreamExt;
    use tokio::sync::mpsc;
    use tokio::time::timeout;

    use super::*;

    /// Edges sent by the test; closing the channel is a line that went away.
    struct FakeEdges(mpsc::UnboundedReceiver<Edge>);

    impl EdgeSource for FakeEdges {
        async fn next_edge(&mut self) -> io::Result<Edge> {
            self.0
                .recv()
                .await
                .ok_or_else(|| io::Error::from(io::ErrorKind::BrokenPipe))
        }
    }

    fn fake() -> (mpsc::UnboundedSender<Edge>, FakeEdges) {
        let (tx, rx) = mpsc::unbounded_channel();
        (tx, FakeEdges(rx))
    }

    fn level(tx: &mpsc::UnboundedSender<Edge>, offset: u32, active: bool) {
        let at = Instant::now();
        tx.send(Edge { offset, active, at }).unwrap();
    }

    fn press(pressed: bool) -> HalEvent {
        HalEvent::Button {
            id: ButtonId::Snooze,
            pressed,
        }
    }

    /// Runs a test on paused time, bounded in real time: a stream that spins on a past
    /// deadline wakes itself forever, so the paused clock never moves and no tokio timeout fires.
    fn paused<F: Future<Output = ()>>(test: impl FnOnce() -> F + Send + 'static) {
        let (done, finished) = std::sync::mpsc::channel();
        let run = std::thread::spawn(move || {
            tokio::runtime::Builder::new_current_thread()
                .enable_time()
                .start_paused(true)
                .build()
                .unwrap()
                .block_on(test());
            let _ = done.send(());
        });
        if let Err(RecvTimeoutError::Timeout) = finished.recv_timeout(Duration::from_secs(10)) {
            panic!("still running after 10 s: the stream spins");
        }
        if let Err(failure) = run.join() {
            std::panic::resume_unwind(failure);
        }
    }

    /// Next item of a stream that must come at once.
    async fn next(events: &mut EventStream) -> Option<io::Result<HalEvent>> {
        timeout(Duration::from_secs(1), events.next())
            .await
            .expect("the stream yields nothing")
    }

    /// Collects what the stream yields within the given time, without real waits.
    async fn within(events: &mut EventStream, ms: u64) -> Vec<HalEvent> {
        let mut out = Vec::new();
        let end = Instant::now() + Duration::from_millis(ms);
        while let Ok(Some(event)) = timeout_at(end, events.next()).await {
            out.push(event.unwrap());
        }
        out
    }

    #[test]
    fn a_bounce_never_gives_two_presses() {
        paused(|| async {
            let (tx, src) = fake();
            let mut events = Box::new(GpioButton::new(
                src,
                ButtonId::Snooze,
                false,
                Duration::from_millis(20),
            ))
            .events();
            for i in 0..10 {
                level(&tx, 0, i % 2 == 0);
                assert_eq!(within(&mut events, 3).await, vec![], "bouncing on press");
            }
            level(&tx, 0, true);
            assert_eq!(within(&mut events, 30).await, vec![press(true)]);
            for i in 0..11 {
                level(&tx, 0, i % 2 == 1);
                assert_eq!(within(&mut events, 1).await, vec![], "bouncing on release");
            }
            assert_eq!(within(&mut events, 30).await, vec![press(false)]);
        })
    }

    #[test]
    fn a_long_press_gives_one_press_and_one_release() {
        paused(|| async {
            let (tx, src) = fake();
            let mut events = Box::new(GpioButton::new(
                src,
                ButtonId::Snooze,
                false,
                Duration::from_millis(20),
            ))
            .events();
            level(&tx, 0, true);
            assert_eq!(within(&mut events, 3000).await, vec![press(true)]);
            level(&tx, 0, false);
            assert_eq!(within(&mut events, 19).await, vec![]);
            assert_eq!(within(&mut events, 2).await, vec![press(false)]);
        })
    }

    #[test]
    fn edges_read_late_are_debounced_at_their_kernel_time() {
        paused(|| async {
            let (tx, src) = fake();
            let mut events = Box::new(GpioButton::new(
                src,
                ButtonId::Snooze,
                false,
                Duration::from_millis(20),
            ))
            .events();
            let t0 = Instant::now();
            let edge = |active, ms| Edge {
                offset: 0,
                active,
                at: t0 + Duration::from_millis(ms),
            };
            assert_eq!(within(&mut events, 200).await, vec![]);
            tx.send(edge(true, 0)).unwrap();
            tx.send(edge(false, 100)).unwrap();
            assert_eq!(
                within(&mut events, 1).await,
                vec![press(true), press(false)]
            );
        })
    }

    #[test]
    fn a_kernel_timestamp_maps_to_the_past() {
        let now = rustix::time::clock_gettime(rustix::time::ClockId::Monotonic);
        let now_ns = now.tv_sec as u64 * 1_000_000_000 + now.tv_nsec as u64;
        let before = Instant::now();
        let at = kernel_time(now_ns - 50_000_000);
        assert!(
            at <= before - Duration::from_millis(49),
            "{:?}",
            before - at
        );
        assert!(
            at >= before - Duration::from_millis(60),
            "{:?}",
            before - at
        );
        assert!(kernel_time(u64::MAX) >= before);
    }

    #[test]
    fn a_glitch_shorter_than_the_period_is_ignored() {
        paused(|| async {
            let (tx, src) = fake();
            let mut events = Box::new(GpioButton::new(
                src,
                ButtonId::Snooze,
                true,
                Duration::from_millis(20),
            ))
            .events();
            level(&tx, 0, false);
            assert_eq!(within(&mut events, 19).await, vec![]);
            level(&tx, 0, true);
            assert_eq!(within(&mut events, 100).await, vec![]);
        })
    }

    #[test]
    fn a_lost_line_ends_the_stream_after_one_error() {
        paused(|| async {
            let (tx, src) = fake();
            let mut events = Box::new(GpioButton::new(
                src,
                ButtonId::Snooze,
                false,
                Duration::from_millis(20),
            ))
            .events();
            level(&tx, 0, true);
            drop(tx);
            assert_eq!(
                next(&mut events).await.unwrap().unwrap_err().kind(),
                io::ErrorKind::BrokenPipe
            );
            assert!(next(&mut events).await.is_none());
            let (tx, src) = fake();
            let mut knob = Box::new(GpioKnob::new(src, 1, (false, false), 4)).events();
            drop(tx);
            assert!(next(&mut knob).await.unwrap().is_err());
            assert!(next(&mut knob).await.is_none());
        })
    }

    /// Gray code sequence of one detent from rest that counts up: B changes first.
    const CW: [(u32, bool); 4] = [(2, true), (1, true), (2, false), (1, false)];

    #[test]
    fn one_detent_gives_exactly_one_step() {
        paused(|| async {
            let (tx, src) = fake();
            let mut events = Box::new(GpioKnob::new(src, 1, (false, false), 4)).events();
            for (offset, active) in CW {
                level(&tx, offset, active);
            }
            assert_eq!(
                within(&mut events, 1).await,
                vec![HalEvent::Knob { delta: 1 }]
            );
            for (offset, active) in CW.iter().rev() {
                level(&tx, *offset, !active);
            }
            assert_eq!(
                within(&mut events, 1).await,
                vec![HalEvent::Knob { delta: -1 }]
            );
        })
    }

    #[test]
    fn contact_bounce_on_the_knob_adds_no_step() {
        paused(|| async {
            let (tx, src) = fake();
            let mut events = Box::new(GpioKnob::new(src, 1, (false, false), 4)).events();
            for (offset, active) in CW {
                for _ in 0..3 {
                    level(&tx, offset, active);
                    level(&tx, offset, !active);
                }
                level(&tx, offset, active);
            }
            assert_eq!(
                within(&mut events, 1).await,
                vec![HalEvent::Knob { delta: 1 }]
            );
        })
    }

    #[test]
    fn a_fast_turn_gives_one_step_per_detent() {
        paused(|| async {
            let (tx, src) = fake();
            let mut events = Box::new(GpioKnob::new(src, 1, (false, false), 4)).events();
            for _ in 0..5 {
                for (offset, active) in CW {
                    level(&tx, offset, active);
                }
            }
            assert_eq!(
                within(&mut events, 1).await,
                vec![HalEvent::Knob { delta: 1 }; 5]
            );
        })
    }

    #[test]
    fn missing_chips_and_lines_are_errors() {
        let kind = |chip: Option<&str>, lines: &[Line]| {
            request(chip, lines, false).err().map(|e| e.kind())
        };
        assert_eq!(
            kind(None, &[Line::Offset(3)]),
            Some(io::ErrorKind::InvalidInput)
        );
        assert_eq!(kind(None, &[]), Some(io::ErrorKind::InvalidInput));
        assert_eq!(
            kind(None, &[Line::Name("melosik-test-none".into())]),
            Some(io::ErrorKind::NotFound)
        );
        assert_eq!(
            kind(Some("melosik-test-none"), &[Line::Offset(0)]),
            Some(io::ErrorKind::NotFound)
        );
        assert_eq!(
            kind(Some("/nonexistent/gpiochip"), &[Line::Offset(0)]),
            Some(io::ErrorKind::Other)
        );
        let dir = tempfile::tempdir().unwrap();
        let not_a_chip = dir.path().join("gpiochip0");
        std::fs::write(&not_a_chip, "").unwrap();
        let chip = not_a_chip.to_str().unwrap();
        assert_eq!(
            kind(Some(chip), &[Line::Offset(0), Line::Offset(1)]),
            Some(io::ErrorKind::Other)
        );
    }
}
