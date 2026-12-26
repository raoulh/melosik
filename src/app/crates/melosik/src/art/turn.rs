//! Whose turn it is to prepare a picture: one at a time, so that the peaks never add up, and
//! the cover of Now Playing before the thumbnails, then the cover of the next track.

use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};

/// The first of them goes first when several wait.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rank {
    Cover,
    Thumbnail,
    /// A cover not on the screen yet. The art thread is the only one to wait at this rank.
    Ahead,
}

pub(crate) struct Turn {
    line: Mutex<Line>,
    freed: Condvar,
}

struct Line {
    busy: bool,
    /// `hurry` came before the next cover waited.
    hurried: bool,
    /// How many wait, by rank.
    waiting: [usize; 3],
}

/// Gives the turn back when dropped, a panic included.
pub(crate) struct Preparing<'a>(&'a Turn, Rank);

impl Turn {
    pub(crate) const fn new() -> Self {
        Self {
            line: Mutex::new(Line {
                busy: false,
                hurried: false,
                waiting: [0; 3],
            }),
            freed: Condvar::new(),
        }
    }

    /// Waits for the preparation in progress, which is never interrupted, and for those of a
    /// better rank.
    pub(crate) fn take(&self, asked: Rank) -> Preparing<'_> {
        let mut rank = asked as usize;
        let mut line = self.lock();
        if asked == Rank::Ahead && line.hurried {
            rank = Rank::Cover as usize;
        }
        line.waiting[rank] += 1;
        while line.busy || line.waiting[..rank].iter().any(|waiting| *waiting > 0) {
            line = self
                .freed
                .wait(line)
                .unwrap_or_else(PoisonError::into_inner);
            // `hurry` moved it.
            if line.waiting[rank] == 0 {
                rank = Rank::Cover as usize;
            }
        }
        line.waiting[rank] -= 1;
        line.busy = true;
        Preparing(self, asked)
    }

    /// The cover of Now Playing waits behind the one of the next track, on the same thread:
    /// that one no longer lets the thumbnails pass, even when it has yet to ask for its turn.
    pub(crate) fn hurry(&self) {
        let mut line = self.lock();
        line.hurried = true;
        let ahead = std::mem::take(&mut line.waiting[Rank::Ahead as usize]);
        line.waiting[Rank::Cover as usize] += ahead;
        self.freed.notify_all();
    }

    #[cfg(test)]
    pub(crate) fn taken(&self) -> bool {
        self.lock().busy
    }

    fn lock(&self) -> MutexGuard<'_, Line> {
        self.line.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Drop for Preparing<'_> {
    fn drop(&mut self) {
        let mut line = self.0.lock();
        line.busy = false;
        // `hurry` was for the art thread, which waits at the two other ranks.
        line.hurried &= self.1 == Rank::Thumbnail;
        drop(line);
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
    fn the_next_cover_waits_for_the_thumbnails_unless_the_current_one_waits_behind_it() {
        for (hurried, want) in [
            (false, ["thumbnail", "ahead"]),
            (true, ["ahead", "thumbnail"]),
        ] {
            let turn = Turn::new();
            let (order, prepared) = mpsc::channel();
            let current = turn.take(Rank::Cover);
            std::thread::scope(|scope| {
                for (rank, name) in [(Rank::Ahead, "ahead"), (Rank::Thumbnail, "thumbnail")] {
                    let (turn, order) = (&turn, order.clone());
                    scope.spawn(move || {
                        let _turn = turn.take(rank);
                        order.send(name).unwrap();
                    });
                }
                queued(&turn, Rank::Ahead, 1);
                queued(&turn, Rank::Thumbnail, 1);
                if hurried {
                    turn.hurry();
                }
                drop(current);
            });
            drop(order);
            assert_eq!(prepared.iter().collect::<Vec<_>>(), want);
            assert_eq!(turn.lock().waiting, [0; 3]);
        }
    }

    /// The art thread asks for its turn a moment after it chose the next cover: the current one
    /// may be asked in between.
    #[test]
    fn a_hurry_before_the_next_cover_waits_is_not_lost_and_counts_once() {
        let turn = Turn::new();
        let mut current = turn.take(Rank::Thumbnail);
        turn.hurry();
        for want in [["ahead", "thumbnail"], ["thumbnail", "ahead"]] {
            let (order, prepared) = mpsc::channel();
            std::thread::scope(|scope| {
                let wait = |rank: Rank, name: &'static str| {
                    let (turn, order) = (&turn, order.clone());
                    scope.spawn(move || {
                        let _turn = turn.take(rank);
                        order.send(name).unwrap();
                    });
                };
                wait(Rank::Thumbnail, "thumbnail");
                queued(&turn, Rank::Thumbnail, 1);
                wait(Rank::Ahead, "ahead");
                let deadline = Instant::now() + Duration::from_secs(10);
                while turn.lock().waiting.iter().sum::<usize>() < 2 {
                    assert!(Instant::now() < deadline, "nobody waits for the turn");
                    std::thread::yield_now();
                }
                drop(current);
            });
            drop(order);
            assert_eq!(prepared.iter().collect::<Vec<_>>(), want);
            current = turn.take(Rank::Thumbnail);
        }
    }

    /// Asked while the next cover is prepared, or answered without a preparation: it says
    /// nothing of the one prepared after that.
    #[test]
    fn a_hurry_is_forgotten_with_the_preparation_it_was_for() {
        for rank in [Rank::Cover, Rank::Ahead] {
            let turn = Turn::new();
            let current = turn.take(rank);
            turn.hurry();
            drop(current);
            assert!(!turn.lock().hurried, "{rank:?}");
        }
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
