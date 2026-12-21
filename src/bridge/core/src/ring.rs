//! Frame ring between the USB side (producer, core 0) and the I2S feeder (consumer,
//! core 1). Only atomic loads and stores are used: the Cortex-M0+ has no compare-and-swap.
//!
//! The consumer plays silence until the producer has filled the ring to its target level,
//! so the output delay starts at a known depth. An empty ring drops back to that state.
//! It counts as an underrun only once the host sends again without a flush in between:
//! the end of a stream and a rate change also empty the ring, and must not flash the LED.
//!
//! A flush is a request counter bumped by core 0 and acknowledged by the consumer, so a
//! request made while the consumer is acknowledging an earlier one is not lost.

use core::cell::UnsafeCell;
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};

use crate::format::Frame;

pub struct Ring<const N: usize> {
    slots: [UnsafeCell<Frame>; N],
    /// Free-running counters: written only by the producer and the consumer respectively.
    head: AtomicUsize,
    tail: AtomicUsize,
    running: AtomicBool,
    /// Written only by the consumer: the ring ran dry while playing.
    starved: AtomicBool,
    /// Written only by core 0 (the producer and the amplifier task share its executor).
    flush_req: AtomicU32,
    flush_ack: AtomicU32,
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
            starved: AtomicBool::new(false),
            flush_req: AtomicU32::new(0),
            flush_ack: AtomicU32::new(0),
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

    #[inline(always)]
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
        if !self.is_running() && !self.flush_pending() && self.level() >= target {
            self.running.store(true, Ordering::Release);
        }
    }

    /// Core 0 side: asks the consumer to drop what is buffered and go silent. Frames
    /// pushed before the consumer acknowledges are dropped too: the producer waits for
    /// `flush_pending` to clear before it starts a new stream.
    pub fn request_flush(&self) {
        self.running.store(false, Ordering::Release);
        let req = self.flush_req.load(Ordering::Relaxed).wrapping_add(1);
        self.flush_req.store(req, Ordering::Release);
    }

    #[inline(always)]
    pub fn flush_pending(&self) -> bool {
        self.flush_req.load(Ordering::Acquire) != self.flush_ack.load(Ordering::Acquire)
    }

    /// Stopped and flushed: the consumer may change the output clock.
    #[inline(always)]
    pub fn is_idle(&self) -> bool {
        !self.is_running() && !self.flush_pending()
    }

    /// Consumer side. `None` means play silence. Inlined so that it runs from RAM with the
    /// I2S feeder, out of reach of flash cache misses.
    #[inline(always)]
    pub fn pop(&self) -> Option<Frame> {
        let req = self.flush_req.load(Ordering::Acquire);
        if req != self.flush_ack.load(Ordering::Relaxed) {
            self.tail
                .store(self.head.load(Ordering::Acquire), Ordering::Release);
            self.starved.store(false, Ordering::Relaxed);
            self.flush_ack.store(req, Ordering::Release);
            return None;
        }
        if !self.running.load(Ordering::Acquire) {
            return None;
        }
        let tail = self.tail.load(Ordering::Relaxed);
        if self.head.load(Ordering::Acquire) == tail {
            self.running.store(false, Ordering::Release);
            self.starved.store(true, Ordering::Relaxed);
            return None;
        }
        // SAFETY: tail != head, so the producer published this slot and will not reuse it
        // before the Release store of tail below.
        let frame = unsafe { *self.slots[tail & (N - 1)].get() };
        self.tail.store(tail.wrapping_add(1), Ordering::Release);
        if self.starved.load(Ordering::Relaxed) {
            self.starved.store(false, Ordering::Relaxed);
            self.underruns.store(
                self.underruns.load(Ordering::Relaxed).wrapping_add(1),
                Ordering::Relaxed,
            );
        }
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
        assert_eq!(r.pop(), None);
        assert!(!r.is_running());
        assert_eq!(r.underruns(), 0, "an empty ring alone is not an underrun");
    }

    #[test]
    fn starvation_counts_once_the_host_sends_again() {
        let r: Ring<8> = Ring::new();
        r.push([1, 1]);
        r.start_when_primed(1);
        assert_eq!(r.pop(), Some([1, 1]));
        assert_eq!(r.pop(), None);
        assert_eq!(r.pop(), None);
        assert_eq!(r.underruns(), 0);
        r.push([2, 2]);
        r.push([3, 3]);
        r.start_when_primed(2);
        assert_eq!(r.pop(), Some([2, 2]));
        assert_eq!(r.underruns(), 1);
        assert_eq!(r.pop(), Some([3, 3]));
        assert_eq!(r.underruns(), 1, "one dry spell counts once");
    }

    #[test]
    fn stop_and_retime_flash_nothing() {
        let r: Ring<8> = Ring::new();
        // End of stream: the ring runs dry, then the host closes the interface.
        r.push([1, 1]);
        r.start_when_primed(1);
        assert_eq!(r.pop(), Some([1, 1]));
        assert_eq!(r.pop(), None);
        r.request_flush();
        assert_eq!(r.pop(), None);
        r.push([2, 2]);
        r.start_when_primed(1);
        assert_eq!(r.pop(), Some([2, 2]));
        // Rate change: flushed while playing, then a new stream starts.
        r.push([3, 3]);
        r.request_flush();
        assert_eq!(r.pop(), None);
        r.push([4, 4]);
        r.start_when_primed(1);
        assert_eq!(r.pop(), Some([4, 4]));
        assert_eq!(r.underruns(), 0);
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
    fn every_flush_request_is_served() {
        let r: Ring<8> = Ring::new();
        assert!(r.is_idle());
        r.request_flush();
        r.request_flush();
        assert!(!r.is_idle());
        assert_eq!(r.pop(), None);
        assert!(r.is_idle());
        // A request after the acknowledgement drops the frames pushed in between.
        r.push([1, 1]);
        r.request_flush();
        r.push([2, 2]);
        assert_eq!(r.pop(), None);
        assert_eq!(r.level(), 0);
        // Frames pushed once the flush is served play.
        r.push([3, 3]);
        r.start_when_primed(1);
        assert!(!r.is_idle());
        assert_eq!(r.pop(), Some([3, 3]));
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
