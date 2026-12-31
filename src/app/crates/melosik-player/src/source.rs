use std::io::{self, Read};
use std::ops::{Deref, DerefMut};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use rtrb::{Consumer, Producer, RingBuffer};

/// Write side of a stream ring.
pub struct StreamProducer {
    ring: Producer<u8>,
    discarded: Arc<AtomicBool>,
}

impl StreamProducer {
    /// The engine dropped this stream on [`Discard`](melosik_core::PlayerCommand::Discard).
    /// Never missed once the ring is seen abandoned.
    pub fn discarded(&self) -> bool {
        self.discarded.load(Ordering::Acquire)
    }
}

impl Deref for StreamProducer {
    type Target = Producer<u8>;

    fn deref(&self) -> &Producer<u8> {
        &self.ring
    }
}

impl DerefMut for StreamProducer {
    fn deref_mut(&mut self) -> &mut Producer<u8> {
        &mut self.ring
    }
}

/// Read side of a stream ring. `Read` never waits: an empty ring is `WouldBlock` while the
/// producer lives, EOF once it is gone.
pub struct StreamConsumer {
    ring: RingView,
    /// Read instead of the ring: its reads wait for bytes.
    pull: Option<Box<dyn Read + Send>>,
    /// Bytes already taken from the ring that a rewind serves again.
    kept: Vec<u8>,
    pos: usize,
    keep: bool,
    blocked: bool,
}

/// Fill level of a ring, shared with the decoder that owns the consumer.
#[derive(Clone)]
pub struct RingView {
    ring: Arc<Mutex<Consumer<u8>>>,
    discarded: Arc<AtomicBool>,
}

pub fn stream_ring(capacity: usize) -> (StreamProducer, StreamConsumer) {
    let (ring, c) = RingBuffer::new(capacity);
    let discarded = Arc::new(AtomicBool::new(false));
    let consumer = StreamConsumer {
        ring: RingView {
            ring: Arc::new(Mutex::new(c)),
            discarded: Arc::clone(&discarded),
        },
        pull: None,
        kept: Vec::new(),
        pos: 0,
        keep: false,
        blocked: false,
    };
    (StreamProducer { ring, discarded }, consumer)
}

impl RingView {
    fn lock(&self) -> std::sync::MutexGuard<'_, Consumer<u8>> {
        self.ring.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Called before the ring is dropped, whose release publishes it to the producer.
    pub(crate) fn discard(&self) {
        self.discarded.store(true, Ordering::Release);
    }

    pub fn available(&self) -> usize {
        self.lock().slots()
    }

    pub fn capacity(&self) -> usize {
        self.lock().buffer().capacity()
    }

    /// The producer is gone: what is in the ring is all there will be.
    pub fn ended(&self) -> bool {
        self.lock().is_abandoned()
    }
}

impl StreamConsumer {
    /// A stream read straight from `src`, on a thread that may wait for it.
    pub(crate) fn pulled(src: impl Read + Send + 'static) -> Self {
        let (_, mut consumer) = stream_ring(1);
        consumer.pull = Some(Box::new(src));
        consumer
    }

    /// A pulled stream never runs dry, so its probe is never tried again: the header read
    /// from here on is not worth a second copy.
    pub(crate) fn settle(&mut self) {
        if self.pull.is_some() {
            self.keep(false);
        }
    }

    pub fn view(&self) -> RingView {
        self.ring.clone()
    }

    /// While on, every byte read can be served again by [`rewind`](Self::rewind); turning it
    /// off forgets the bytes already read.
    pub(crate) fn keep(&mut self, on: bool) {
        self.keep = on;
        if !on {
            self.kept.drain(..self.pos);
            self.kept.shrink_to_fit();
            self.pos = 0;
        }
    }

    pub(crate) fn rewind(&mut self) {
        self.pos = 0;
        self.blocked = false;
    }

    pub(crate) fn kept(&self) -> usize {
        self.kept.len()
    }

    /// A read found the ring empty since the last rewind. This tells an empty ring from the end
    /// of the stream behind readers that take any failed read as the end, as the symphonia
    /// probe does.
    pub(crate) fn take_blocked(&mut self) -> bool {
        std::mem::take(&mut self.blocked)
    }

    /// Calls `f` with the bytes the next reads return, in order, without taking them.
    pub(crate) fn peek<T>(&self, f: impl FnOnce([&[u8]; 3]) -> T) -> T {
        let mut c = self.ring.lock();
        let n = c.slots();
        let chunk = c.read_chunk(n);
        let (a, b) = chunk
            .as_ref()
            .map_or((&[][..], &[][..]), |ch| ch.as_slices());
        f([&self.kept[self.pos..], a, b])
    }

    fn read_ring(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if let Some(src) = &mut self.pull {
            return src.read(buf);
        }
        let mut c = self.ring.lock();
        // Checked before the read, so that every byte pushed before the producer left is read.
        let ended = c.is_abandoned();
        match c.read(buf) {
            Ok(n) => Ok(n),
            Err(e) if e.kind() != io::ErrorKind::WouldBlock => Err(e),
            Err(_) if ended => Ok(0),
            Err(e) => {
                self.blocked = true;
                Err(e)
            }
        }
    }
}

impl Read for StreamConsumer {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        if self.pos < self.kept.len() {
            let n = buf.len().min(self.kept.len() - self.pos);
            buf[..n].copy_from_slice(&self.kept[self.pos..self.pos + n]);
            self.pos += n;
            if !self.keep && self.pos == self.kept.len() {
                self.kept = Vec::new();
                self.pos = 0;
            }
            return Ok(n);
        }
        let n = self.read_ring(buf)?;
        if self.keep {
            self.kept.extend_from_slice(&buf[..n]);
            self.pos = self.kept.len();
        }
        Ok(n)
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use super::*;

    #[test]
    fn a_header_read_whole_leaves_no_copy() {
        let (mut p, mut c) = stream_ring(4096);
        p.write_all(&[7; 4096]).unwrap();
        c.keep(true);
        c.read_exact(&mut [0; 3000]).unwrap();
        assert!(c.kept.capacity() >= 3000);
        c.keep(false);
        assert_eq!(c.kept.capacity(), 0);
    }
}
