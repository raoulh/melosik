//! The changes of an alarm asked on the screen, kept apart from what the alarm turns off on the
//! server by itself: each goes over its own connection, and a wish just made must not be undone.

use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering::Relaxed;

use tokio::sync::{Mutex, MutexGuard};

#[derive(Default)]
pub(crate) struct Edits {
    /// The alarm counts those it was told of: with fewer, it decided without the last one.
    begun: AtomicU64,
    turn: Mutex<()>,
}

/// Held while the server is asked for the change.
pub(crate) type EditTurn<'a> = MutexGuard<'a, ()>;

impl Edits {
    pub(crate) fn begin(&self) {
        self.begun.fetch_add(1, Relaxed);
    }

    pub(crate) async fn turn(&self) -> EditTurn<'_> {
        self.turn.lock().await
    }

    /// `None` when a change began that whoever counted `seen` was not told of.
    pub(crate) async fn turn_after(&self, seen: u64) -> Option<EditTurn<'_>> {
        let turn = self.turn().await;
        (self.begun.load(Relaxed) == seen).then_some(turn)
    }
}
