//! The knob turns of a ring, on their way to the alarm.

use std::sync::atomic::AtomicI32;
use std::sync::atomic::Ordering::Relaxed;

use tokio::sync::Notify;

/// Added up while the alarm is busy: a fast knob never fills the queue Snooze and Stop go
/// through.
#[derive(Debug, Default)]
pub struct Turns {
    points: AtomicI32,
    more: Notify,
}

impl Turns {
    pub fn add(&self, points: i32) {
        self.points.fetch_add(points, Relaxed);
        self.more.notify_one();
    }

    /// Volume points turned since the last call.
    pub fn take(&self) -> i32 {
        self.points.swap(0, Relaxed)
    }

    /// The same, once there are some. Nothing is lost when it is dropped before its end.
    pub async fn next(&self) -> i32 {
        loop {
            self.more.notified().await;
            let points = self.take();
            if points != 0 {
                return points;
            }
        }
    }
}
