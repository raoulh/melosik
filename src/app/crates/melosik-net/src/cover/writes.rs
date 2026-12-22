//! One cover written at a time, and none read while an abandoned write holds its bytes.

use std::sync::Arc;

use tokio::sync::watch;

#[derive(Debug, Default)]
struct State {
    writing: bool,
    /// The fetch that wanted the cover being written was dropped.
    abandoned: bool,
    /// Fetches waiting for the abandoned write.
    readers: usize,
}

impl State {
    /// A waiting reader goes before the next write, so that it waits for one write only.
    fn open(&self) -> bool {
        !self.writing && self.readers == 0
    }
}

#[derive(Debug, Default)]
pub(super) struct Writes(Arc<watch::Sender<State>>);

impl Writes {
    /// Returns once no abandoned write holds a cover.
    pub(super) async fn room_to_read(&self) {
        self.0.send_modify(|s| s.readers += 1);
        let _reader = Reader(&self.0);
        drop(self.0.subscribe().wait_for(|s| !s.abandoned).await);
    }

    pub(super) async fn turn(&self) -> Writing {
        while !self.0.send_if_modified(|s| {
            let open = s.open();
            s.writing |= open;
            open
        }) {
            drop(self.0.subscribe().wait_for(State::open).await);
        }
        Writing(self.0.clone())
    }

    /// The write under way no longer has a fetch waiting for it.
    pub(super) fn abandon(&self) {
        self.0.send_if_modified(|s| {
            s.abandoned = s.writing;
            false
        });
    }
}

struct Reader<'a>(&'a watch::Sender<State>);

impl Drop for Reader<'_> {
    fn drop(&mut self) {
        self.0.send_modify(|s| s.readers -= 1);
    }
}

/// The turn to write, given back when dropped, a panic of the write included.
#[derive(Debug)]
pub(super) struct Writing(Arc<watch::Sender<State>>);

impl Drop for Writing {
    fn drop(&mut self) {
        self.0.send_modify(|s| {
            s.writing = false;
            s.abandoned = false;
        });
    }
}

#[cfg(test)]
mod tests {
    use std::pin::{Pin, pin};
    use std::task::{Context, Poll, Waker};

    use super::*;

    fn poll<F: Future>(f: Pin<&mut F>) -> Poll<F::Output> {
        f.poll(&mut Context::from_waker(Waker::noop()))
    }

    #[test]
    fn a_reader_waits_for_one_abandoned_write_even_with_another_queued() {
        let writes = Writes::default();
        let Poll::Ready(first) = poll(pin!(writes.turn())) else {
            panic!("nothing is written yet");
        };
        assert!(
            poll(pin!(writes.room_to_read())).is_ready(),
            "a write still wanted holds nobody back"
        );
        let mut queued = pin!(writes.turn());
        assert!(poll(queued.as_mut()).is_pending(), "one write at a time");
        writes.abandon();
        {
            let mut reader = pin!(writes.room_to_read());
            assert!(poll(reader.as_mut()).is_pending());
            drop(first);
            assert!(
                poll(queued.as_mut()).is_pending(),
                "the reader goes before the queued write"
            );
            assert!(poll(reader.as_mut()).is_ready());
        }
        assert!(poll(queued.as_mut()).is_ready());
    }

    #[test]
    fn a_dropped_reader_does_not_hold_the_writes() {
        let writes = Writes::default();
        let Poll::Ready(first) = poll(pin!(writes.turn())) else {
            panic!("nothing is written yet");
        };
        writes.abandon();
        {
            let mut reader = pin!(writes.room_to_read());
            assert!(poll(reader.as_mut()).is_pending());
        }
        drop(first);
        assert!(poll(pin!(writes.turn())).is_ready());
    }

    #[test]
    fn nothing_is_abandoned_without_a_write() {
        let writes = Writes::default();
        writes.abandon();
        assert!(poll(pin!(writes.room_to_read())).is_ready());
    }
}
