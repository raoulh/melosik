use std::collections::VecDeque;
use std::io;
use std::pin::Pin;
use std::task::{Context, Poll};

use futures_core::Stream;
use melosik_core::HalEvent;

use crate::{EventStream, InputSource};

/// Yields the given events in order, then ends, as a device that went away.
#[derive(Debug, Default)]
pub struct FakeInput {
    events: VecDeque<Result<HalEvent, io::ErrorKind>>,
}

impl FakeInput {
    pub fn new(events: impl IntoIterator<Item = Result<HalEvent, io::ErrorKind>>) -> Self {
        Self {
            events: events.into_iter().collect(),
        }
    }
}

impl Stream for FakeInput {
    type Item = io::Result<HalEvent>;

    fn poll_next(mut self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        Poll::Ready(self.events.pop_front().map(|e| e.map_err(io::Error::from)))
    }
}

impl InputSource for FakeInput {
    fn events(self: Box<Self>) -> EventStream {
        Box::pin(*self)
    }
}

#[cfg(test)]
mod tests {
    use std::task::Waker;

    use super::*;

    #[test]
    fn yields_events_then_ends() {
        let src: Box<dyn InputSource> = Box::new(FakeInput::new([
            Ok(HalEvent::Knob { delta: 1 }),
            Err(io::ErrorKind::BrokenPipe),
        ]));
        let mut stream = src.events();
        let mut cx = Context::from_waker(Waker::noop());
        let Poll::Ready(Some(Ok(first))) = stream.as_mut().poll_next(&mut cx) else {
            panic!()
        };
        assert_eq!(first, HalEvent::Knob { delta: 1 });
        let Poll::Ready(Some(Err(e))) = stream.as_mut().poll_next(&mut cx) else {
            panic!()
        };
        assert_eq!(e.kind(), io::ErrorKind::BrokenPipe);
        assert!(matches!(
            stream.as_mut().poll_next(&mut cx),
            Poll::Ready(None)
        ));
    }
}
