//! Position in the track of the frame being heard: the silence written to hold a sync group
//! does not count, the frames skipped to catch it up do, and neither before it is heard.

use std::collections::VecDeque;

/// Preallocated so that the audio thread never grows it. Past it, the oldest marks count as
/// heard early, which the floor on the position hides.
const MARKS: usize = 64;

/// Silence written from `at` on, then `skip` frames of the track dropped after it.
#[derive(Clone, Copy, Debug)]
struct Mark {
    at: u64,
    silence: u64,
    skip: u64,
}

impl Mark {
    fn end(&self) -> u64 {
        self.at + self.silence
    }
}

/// Positions count the frames written to the output since the engine started.
#[derive(Debug)]
pub(crate) struct Timeline {
    written: u64,
    origin: u64,
    silence: u64,
    skipped: u64,
    marks: VecDeque<Mark>,
    last: u64,
    running: bool,
    ahead: u64,
}

impl Timeline {
    pub(crate) fn new() -> Self {
        Self {
            written: 0,
            origin: 0,
            silence: 0,
            skipped: 0,
            marks: VecDeque::with_capacity(MARKS),
            running: false,
            last: 0,
            ahead: 0,
        }
    }

    pub(crate) fn audio(&mut self, frames: u64) {
        self.written += frames;
    }

    pub(crate) fn silence(&mut self, frames: u64) {
        match self.marks.back_mut() {
            Some(m) if m.skip == 0 && m.end() == self.written => m.silence += frames,
            _ => self.push(Mark {
                at: self.written,
                silence: frames,
                skip: 0,
            }),
        }
        self.written += frames;
    }

    pub(crate) fn skip(&mut self, frames: u64) {
        match self.marks.back_mut() {
            Some(m) if m.end() == self.written => m.skip += frames,
            _ => self.push(Mark {
                at: self.written,
                silence: 0,
                skip: frames,
            }),
        }
    }

    /// The next frame written starts a track.
    pub(crate) fn restart(&mut self) {
        self.origin = self.written;
        self.silence = 0;
        self.skipped = 0;
        self.marks.clear();
        self.last = 0;
    }

    /// Frames of the track heard, with `delay` frames written but not yet heard. Never goes
    /// back within a track.
    pub(crate) fn elapsed(&mut self, delay: u64) -> u64 {
        let heard = self.written.saturating_sub(delay);
        while let Some(m) = self.marks.front().copied().filter(|m| m.end() <= heard) {
            self.fold(m);
        }
        let partial = self.marks.front().map_or(0, |m| heard.saturating_sub(m.at));
        let pos = (heard.saturating_sub(self.origin) + self.skipped)
            .saturating_sub(self.silence + partial);
        // A delay past all that was written is audio from before this timeline: nothing of
        // the track is heard yet, whatever the saturated `heard` says.
        self.running = delay <= self.written
            && heard >= self.origin
            && self.marks.front().is_none_or(|m| heard < m.at)
            && pos >= self.last;
        self.last = self.last.max(pos);
        self.ahead = if self.running {
            self.marks.front().map_or(self.written, |m| m.at) - heard
        } else {
            0
        };
        self.last
    }

    /// Whether the frame heard at the last `elapsed` is audio of this track past the floor, so
    /// that the position moves on with the clock until the next one.
    pub(crate) fn running(&self) -> bool {
        self.running
    }

    /// Frames of this track audio written after the frame heard at the last `elapsed`, before
    /// any silence or skip: how far the position can move on without another write.
    pub(crate) fn ahead(&self) -> u64 {
        self.ahead
    }

    fn push(&mut self, mark: Mark) {
        if self.marks.len() == MARKS
            && let Some(old) = self.marks.front().copied()
        {
            self.fold(old);
        }
        self.marks.push_back(mark);
    }

    fn fold(&mut self, m: Mark) {
        self.marks.pop_front();
        self.silence += m.silence;
        self.skipped += m.skip;
    }
}
