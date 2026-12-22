//! Whose turn it is to prepare a picture: one at a time, so that the peaks never add up, and
//! the cover of Now Playing before the thumbnails.

use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};

/// The first of them goes first when several wait.
#[derive(Clone, Copy)]
pub(crate) enum Rank {
    Cover,
    Thumbnail,
}

pub(crate) struct Turn {
    line: Mutex<Line>,
    freed: Condvar,
}

struct Line {
    busy: bool,
    /// How many wait, by rank.
    waiting: [usize; 2],
}

/// Gives the turn back when dropped, a panic included.
pub(crate) struct Preparing<'a>(&'a Turn);

impl Turn {
    pub(crate) const fn new() -> Self {
        Self {
            line: Mutex::new(Line {
                busy: false,
                waiting: [0; 2],
            }),
            freed: Condvar::new(),
        }
    }

    /// Waits for the preparation in progress, which is never interrupted, and for those of a
    /// better rank.
    pub(crate) fn take(&self, rank: Rank) -> Preparing<'_> {
        let rank = rank as usize;
        let mut line = self.lock();
        line.waiting[rank] += 1;
        while line.busy || line.waiting[..rank].iter().any(|waiting| *waiting > 0) {
            line = self
                .freed
                .wait(line)
                .unwrap_or_else(PoisonError::into_inner);
        }
        line.waiting[rank] -= 1;
        line.busy = true;
        Preparing(self)
    }

    fn lock(&self) -> MutexGuard<'_, Line> {
        self.line.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Drop for Preparing<'_> {
    fn drop(&mut self) {
        self.0.lock().busy = false;
        // All of them: the one a single wake would reach may have to let another pass.
        self.0.freed.notify_all();
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::panic::{self, AssertUnwindSafe};
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    use super::*;

    /// Returns once `count` callers of `rank` at least wait for the turn.
    pub(crate) fn queued(turn: &Turn, rank: Rank, count: usize) {
        let deadline = Instant::now() + Duration::from_secs(10);
        while turn.lock().waiting[rank as usize] < count {
            assert!(Instant::now() < deadline, "nobody waits for the turn");
            std::thread::yield_now();
        }
    }

    #[test]
    fn the_cover_goes_before_the_thumbnails_already_waiting() {
        let turn = Turn::new();
        let (order, prepared) = mpsc::channel();
        let current = turn.take(Rank::Thumbnail);
        std::thread::scope(|scope| {
            let wait = |rank: Rank, name: &'static str| {
                let (turn, order) = (&turn, order.clone());
                scope.spawn(move || {
                    let _turn = turn.take(rank);
                    order.send(name).unwrap();
                });
            };
            wait(Rank::Thumbnail, "thumbnail");
            wait(Rank::Thumbnail, "thumbnail");
            queued(&turn, Rank::Thumbnail, 2);
            wait(Rank::Cover, "cover");
            queued(&turn, Rank::Cover, 1);
            // The thumbnail in progress is not interrupted.
            assert!(prepared.try_recv().is_err());
            drop(current);
        });
        drop(order);
        let order: Vec<_> = prepared.iter().collect();
        assert_eq!(order, ["cover", "thumbnail", "thumbnail"]);
    }

    #[test]
    fn a_panic_gives_the_turn_back() {
        for rank in [Rank::Cover, Rank::Thumbnail] {
            let turn = Turn::new();
            let panicked = panic::catch_unwind(AssertUnwindSafe(|| {
                let _turn = turn.take(rank);
                panic!("a decoder bug");
            }));
            assert!(panicked.is_err());
            assert!(!turn.lock().busy);
            drop(turn.take(Rank::Thumbnail));
        }
    }
}
