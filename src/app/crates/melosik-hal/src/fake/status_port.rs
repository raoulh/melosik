use std::collections::VecDeque;
use std::io;
use std::pin::Pin;
use std::task::{Context, Poll};

use futures_core::Stream;

use crate::{ChunkStream, StatusPort};

/// Yields the given chunks in order, then ends, as a device that went away.
#[derive(Debug, Default)]
pub struct FakeStatusPort {
    chunks: VecDeque<Result<Vec<u8>, io::ErrorKind>>,
}

impl FakeStatusPort {
    pub fn new(chunks: impl IntoIterator<Item = Result<Vec<u8>, io::ErrorKind>>) -> Self {
        Self {
            chunks: chunks.into_iter().collect(),
        }
    }
}

impl Stream for FakeStatusPort {
    type Item = io::Result<Vec<u8>>;

    fn poll_next(mut self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        Poll::Ready(self.chunks.pop_front().map(|c| c.map_err(io::Error::from)))
    }
}

impl StatusPort for FakeStatusPort {
    fn chunks(self: Box<Self>) -> ChunkStream {
        Box::pin(*self)
    }
}

#[cfg(test)]
mod tests {
    use std::task::Waker;

    use super::*;

    #[test]
    fn yields_chunks_then_ends() {
        let port: Box<dyn StatusPort> = Box::new(FakeStatusPort::new([
            Ok(b"t=1".to_vec()),
            Err(io::ErrorKind::BrokenPipe),
        ]));
        let mut chunks = port.chunks();
        let mut cx = Context::from_waker(Waker::noop());
        assert!(matches!(
            chunks.as_mut().poll_next(&mut cx),
            Poll::Ready(Some(Ok(c))) if c == b"t=1"
        ));
        assert!(matches!(
            chunks.as_mut().poll_next(&mut cx),
            Poll::Ready(Some(Err(e))) if e.kind() == io::ErrorKind::BrokenPipe
        ));
        assert!(matches!(
            chunks.as_mut().poll_next(&mut cx),
            Poll::Ready(None)
        ));
    }
}
