//! Frame ring between the USB side (producer, core 0) and the I2S feeder (consumer,
//! core 1). Only atomic loads and stores are used: the Cortex-M0+ has no compare-and-swap.
//!
//! The consumer plays silence until the producer has filled the ring to its target level,
//! so the output delay starts at a known depth. An underrun drops back to that state.

use core::cell::UnsafeCell;
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};

use crate::format::Frame;

pub struct Ring<const N: usize> {
    slots: [UnsafeCell<Frame>; N],
    /// Free-running counters: written only by the producer and the consumer respectively.
    head: AtomicUsize,
    tail: AtomicUsize,
    running: AtomicBool,
    flush: AtomicBool,
    underruns: AtomicU32,
    overruns: AtomicU32,
}

// SAFETY: a slot is written by the producer only while it lies outside [tail, head), and
// read by the consumer only while inside; the Release store of head publishes the slot
// before the consumer can see it, and the Release store of tail frees it.
unsafe impl<const N: usize> Sync for Ring<N> {}

impl<const N: usize> Default for Ring<N> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const N: usize> Ring<N> {
    const CAPACITY_IS_POWER_OF_TWO: () = assert!(N.is_power_of_two());

    pub const fn new() -> Self {
        let () = Self::CAPACITY_IS_POWER_OF_TWO;
        Ring {
            slots: [const { UnsafeCell::new([0; 2]) }; N],
            head: AtomicUsize::new(0),
            tail: AtomicUsize::new(0),
            running: AtomicBool::new(false),
            flush: AtomicBool::new(false),
            underruns: AtomicU32::new(0),
            overruns: AtomicU32::new(0),
        }
    }

    pub const fn capacity(&self) -> usize {
        N
    }

    pub fn level(&self) -> usize {
        self.head
            .load(Ordering::Acquire)
            .wrapping_sub(self.tail.load(Ordering::Acquire))
    }

    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::Acquire)
    }

    pub fn underruns(&self) -> u32 {
        self.underruns.load(Ordering::Relaxed)
    }

    pub fn overruns(&self) -> u32 {
        self.overruns.load(Ordering::Relaxed)
    }

    /// Producer side. A full ring drops the frame and counts an overrun.
    pub fn push(&self, frame: Frame) -> bool {
        let head = self.head.load(Ordering::Relaxed);
        let tail = self.tail.load(Ordering::Acquire);
        if head.wrapping_sub(tail) >= N {
            self.overruns.store(
                self.overruns.load(Ordering::Relaxed).wrapping_add(1),
                Ordering::Relaxed,
            );
            return false;
        }
        // SAFETY: the slot at head is outside [tail, head), so the consumer does not touch it.
        unsafe { *self.slots[head & (N - 1)].get() = frame };
        self.head.store(head.wrapping_add(1), Ordering::Release);
        true
    }

    /// Producer side: lets the consumer start once the ring holds `target` frames.
    pub fn start_when_primed(&self, target: usize) {
        if !self.is_running() && !self.flush.load(Ordering::Acquire) && self.level() >= target {
            self.running.store(true, Ordering::Release);
        }
    }

    /// Producer side: asks the consumer to drop what is buffered and go silent.
    pub fn request_flush(&self) {
        self.running.store(false, Ordering::Release);
        self.flush.store(true, Ordering::Release);
    }

    pub fn flush_pending(&self) -> bool {
        self.flush.load(Ordering::Acquire)
    }

    /// Consumer side. `None` means play silence.
    pub fn pop(&self) -> Option<Frame> {
        if self.flush.load(Ordering::Acquire) {
            self.tail
                .store(self.head.load(Ordering::Acquire), Ordering::Release);
            self.flush.store(false, Ordering::Release);
            return None;
        }
        if !self.running.load(Ordering::Acquire) {
            return None;
        }
        let tail = self.tail.load(Ordering::Relaxed);
        if self.head.load(Ordering::Acquire) == tail {
            self.running.store(false, Ordering::Release);
            self.underruns.store(
                self.underruns.load(Ordering::Relaxed).wrapping_add(1),
                Ordering::Relaxed,
            );
            return None;
        }
        // SAFETY: tail != head, so the producer published this slot and will not reuse it
        // before the Release store of tail below.
        let frame = unsafe { *self.slots[tail & (N - 1)].get() };
        self.tail.store(tail.wrapping_add(1), Ordering::Release);
        Some(frame)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn silent_until_primed() {
        let r: Ring<8> = Ring::default();
        assert_eq!(r.capacity(), 8);
        assert!(r.push([1, 1]));
        r.start_when_primed(2);
        assert!(!r.is_running());
        assert_eq!(r.pop(), None);
        assert!(r.push([2, 2]));
        r.start_when_primed(2);
        assert!(r.is_running());
        assert_eq!(r.pop(), Some([1, 1]));
        assert_eq!(r.pop(), Some([2, 2]));
        assert_eq!(r.underruns(), 0);
        assert_eq!(r.pop(), None);
        assert_eq!(r.underruns(), 1);
        assert!(!r.is_running());
    }

    #[test]
    fn full_ring_counts_overruns() {
        let r: Ring<4> = Ring::new();
        for i in 0..4 {
            assert!(r.push([i, i]));
        }
        assert!(!r.push([9, 9]));
        assert_eq!(r.overruns(), 1);
        assert_eq!(r.level(), 4);
    }

    #[test]
    fn flush_drops_buffered_frames() {
        let r: Ring<8> = Ring::new();
        for i in 0..4 {
            r.push([i, i]);
        }
        r.start_when_primed(4);
        r.request_flush();
        assert!(r.flush_pending());
        r.start_when_primed(1);
        assert!(
            !r.is_running(),
            "no restart before the consumer has flushed"
        );
        assert_eq!(r.pop(), None);
        assert!(!r.flush_pending());
        assert_eq!(r.level(), 0);
        assert_eq!(r.underruns(), 0);
    }

    #[test]
    fn counters_wrap_around() {
        let r: Ring<4> = Ring::new();
        for i in 0..1000u32 {
            assert!(r.push([i, !i]));
            r.start_when_primed(1);
            assert_eq!(r.pop(), Some([i, !i]));
        }
    }

    #[test]
    fn two_threads_keep_order() {
        static RING: Ring<64> = Ring::new();
        const COUNT: u32 = 200_000;
        let producer = std::thread::spawn(|| {
            let mut i = 0;
            while i < COUNT {
                if RING.push([i, i.wrapping_mul(3)]) {
                    i += 1;
                }
                RING.start_when_primed(16);
            }
            // The tail may be shorter than the priming level.
            RING.start_when_primed(0);
        });
        let mut next = 0;
        while next < COUNT {
            if let Some([l, r]) = RING.pop() {
                assert_eq!(l, next);
                assert_eq!(r, next.wrapping_mul(3));
                next += 1;
            } else {
                std::hint::spin_loop();
            }
        }
        producer.join().ok();
    }
}
