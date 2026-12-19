//! Stamp records written beside a capture, by the bench pacer for the reference player and by
//! Melosik's file output. A line `first frames at_ns late_ns pipe_bytes` says that frames
//! `first..first + frames` of the capture leave the output from `at_ns` on, one every `1/rate`,
//! on `CLOCK_MONOTONIC`. Method and error budget: `docs/software/tests.md`, "Stamped captures".

use std::ops::Range;
use std::path::Path;

use crate::pcm::{Offset, PcmError, Search, find_offset};

const NS: i128 = 1_000_000_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Block {
    pub first: usize,
    pub frames: usize,
    pub at_ns: i64,
    /// How long after its tick the pacer read this block, refill waits included; 0 for Melosik.
    pub late_ns: i64,
    /// Bytes queued in the pacer's input pipe before the read, this block's included; 0 for
    /// Melosik.
    pub pipe_bytes: usize,
}

pub fn parse(text: &str) -> Result<Vec<Block>, PcmError> {
    let mut blocks: Vec<Block> = Vec::new();
    let mut next = 0;
    for (i, l) in text.lines().enumerate() {
        let line = i + 1;
        let bad = |reason| PcmError::Stamps { line, reason };
        let f: Vec<&str> = l.split_ascii_whitespace().collect();
        let [first, frames, at, late, pipe] = f[..] else {
            return Err(bad("five fields expected"));
        };
        let n = |s: &str| s.parse::<usize>().map_err(|_| bad("not a count"));
        let t = |s: &str| s.parse::<i64>().map_err(|_| bad("not a time"));
        let b = Block {
            first: n(first)?,
            frames: n(frames)?,
            at_ns: t(at)?,
            late_ns: t(late)?,
            pipe_bytes: n(pipe)?,
        };
        let end = b
            .first
            .checked_add(b.frames)
            .ok_or_else(|| bad("block ends past usize"))?;
        if b.first < next {
            return Err(bad("blocks overlap or go back"));
        }
        next = end;
        blocks.push(b);
    }
    Ok(blocks)
}

pub fn read(path: &Path) -> Result<Vec<Block>, PcmError> {
    let text = std::fs::read_to_string(path).map_err(|e| PcmError::Io {
        path: path.display().to_string(),
        reason: e.to_string(),
    })?;
    parse(&text)
}

fn block_of(blocks: &[Block], frame: usize) -> Result<&Block, PcmError> {
    let i = blocks.partition_point(|b| b.first <= frame);
    blocks[..i]
        .last()
        .filter(|b| b.first.checked_add(b.frames).is_some_and(|end| frame < end))
        .ok_or(PcmError::Unstamped(frame))
}

/// Time `frame` leaves the output, in ns on `CLOCK_MONOTONIC`.
pub fn frame_time(blocks: &[Block], frame: usize, rate: u32) -> Result<i64, PcmError> {
    if rate == 0 {
        return Err(PcmError::Param("rate 0"));
    }
    let b = block_of(blocks, frame)?;
    let since = (frame - b.first) as i128 * NS / i128::from(rate);
    Ok(b.at_ns + since as i64)
}

/// How far the reported position runs ahead of the capture: the fullest the pacer's pipe got,
/// as a duration. The writer counts a frame as played once it is in the pipe.
pub fn lead_ns(blocks: &[Block], frame_bytes: usize, rate: u32) -> i64 {
    let most = blocks.iter().map(|b| b.pipe_bytes).max().unwrap_or(0);
    let per_s = frame_bytes as i128 * i128::from(rate);
    if per_s == 0 {
        return 0;
    }
    (most as i128 * NS / per_s) as i64
}

/// How a record kept its schedule over a span of frames. An offset read in the span holds its
/// error budget only if the span is valid: `docs/software/tests.md`, "Stamped captures".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Window {
    /// Blocks that overlap the span.
    pub blocks: usize,
    /// Largest `late_ns` of those blocks.
    pub late_ns: i64,
    /// A block starting inside the span is stamped more than a tick away from where the block
    /// before it puts its first frame: the schedule restarted, which `late_ns` does not show.
    pub restarted: bool,
}

impl Window {
    pub fn valid(&self, late_max_ns: i64) -> bool {
        self.blocks > 0 && !self.restarted && self.late_ns <= late_max_ns
    }
}

pub fn window(
    blocks: &[Block],
    frames: Range<usize>,
    rate: u32,
    tick_ns: i64,
) -> Result<Window, PcmError> {
    if rate == 0 {
        return Err(PcmError::Param("rate 0"));
    }
    let mut w = Window {
        blocks: 0,
        late_ns: 0,
        restarted: false,
    };
    let mut before: Option<&Block> = None;
    for b in blocks {
        if b.first < frames.end && b.first.saturating_add(b.frames) > frames.start {
            w.blocks += 1;
            w.late_ns = w.late_ns.max(b.late_ns);
            if let Some(p) = before.filter(|_| b.first > frames.start) {
                let since = (b.first - p.first) as i128 * NS / i128::from(rate);
                let off = i128::from(b.at_ns) - (i128::from(p.at_ns) + since);
                w.restarted |= off.abs() > i128::from(tick_ns);
            }
        }
        before = Some(b);
    }
    Ok(w)
}

/// One side of a stamped comparison.
#[derive(Debug, Clone, Copy)]
pub struct Stamped<'a> {
    pub mono: &'a [i32],
    /// Frame the content search starts from, so long leading silences need no huge shift.
    pub from: usize,
    pub blocks: &'a [Block],
    pub rate: u32,
    pub lead_ns: i64,
}

impl<'a> Stamped<'a> {
    fn tail(&self) -> &'a [i32] {
        self.mono.get(self.from..).unwrap_or_default()
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StampedOffset {
    /// Which frames of the two captures carry the same content, from `a.from` and `b.from`.
    pub content: Offset,
    /// Time `b` plays a piece of content minus the time `a` plays it: positive when `b` is
    /// late.
    pub raw_ns: i64,
    /// `raw_ns` with each side's lead taken out of its stamps.
    pub corrected_ns: i64,
    /// Larger wake-up lateness of the two blocks the times were read from.
    pub late_ns: i64,
}

pub fn stamped_offset(a: &Stamped, b: &Stamped, search: Search) -> Result<StampedOffset, PcmError> {
    let content = find_offset(a.tail(), b.tail(), search)?;
    let fa = a.from + search.max_shift;
    // The shift is within `max_shift` either way, so `fb` is never before `b.from`.
    let fb = (b.from + search.max_shift) as i64 + content.frames;
    let fb = fb as usize;
    let ta = frame_time(a.blocks, fa, a.rate)?;
    let tb = frame_time(b.blocks, fb, b.rate)?;
    let late_ns = block_of(a.blocks, fa)?
        .late_ns
        .max(block_of(b.blocks, fb)?.late_ns);
    Ok(StampedOffset {
        content,
        raw_ns: tb - ta,
        corrected_ns: (tb - b.lead_ns) - (ta - a.lead_ns),
        late_ns,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 8000;
    const FRAME_NS: i64 = 125_000;
    const SEARCH: Search = Search {
        window: 2000,
        max_shift: 400,
    };

    fn noise(n: usize, seed: u32) -> Vec<i32> {
        let mut x = seed;
        (0..n)
            .map(|_| {
                x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (x as i32) >> 4
            })
            .collect()
    }

    /// Blocks of `size` frames covering `n`, the first one leaving at `at_ns`.
    fn paced(n: usize, size: usize, at_ns: i64) -> Vec<Block> {
        (0..n.div_ceil(size))
            .map(|i| Block {
                first: i * size,
                frames: size.min(n - i * size),
                at_ns: at_ns + (i * size) as i64 * FRAME_NS,
                late_ns: 0,
                pipe_bytes: 0,
            })
            .collect()
    }

    fn side<'a>(mono: &'a [i32], blocks: &'a [Block]) -> Stamped<'a> {
        Stamped {
            mono,
            from: 0,
            blocks,
            rate: RATE,
            lead_ns: 0,
        }
    }

    #[test]
    fn records_are_parsed_line_by_line() {
        let b = parse("0 8 100 3 4096\n8 0 200 0 0\n8 2 300 0 12\n").unwrap();
        assert_eq!(b.len(), 3);
        assert_eq!(
            b[0],
            Block {
                first: 0,
                frames: 8,
                at_ns: 100,
                late_ns: 3,
                pipe_bytes: 4096
            }
        );
        assert_eq!(parse("").unwrap(), []);
        for (text, line) in [
            ("0 8 100 0", 1),
            ("0 8 100 0 0 0", 1),
            ("0 8 x 0 0", 1),
            ("0 -8 1 0 0", 1),
            ("0 8 1 0 0\n7 1 2 0 0", 2),
            ("4 8 1 0 0\n0 1 2 0 0", 2),
        ] {
            assert!(
                matches!(parse(text), Err(PcmError::Stamps { line: l, .. }) if l == line),
                "{text}"
            );
        }
    }

    #[test]
    fn records_are_read_from_their_file() {
        let path = std::env::temp_dir().join(format!("stamps-{}.rec", std::process::id()));
        std::fs::write(&path, "0 2 5 0 0\n").unwrap();
        assert_eq!(read(&path).unwrap()[0].at_ns, 5);
        std::fs::remove_file(&path).unwrap();
        let err = read(&path).unwrap_err();
        assert!(err.to_string().contains("stamps-"), "{err}");
    }

    #[test]
    fn a_frame_inside_a_block_leaves_after_the_frames_before_it() {
        let b = parse("0 10 1000 0 0\n20 10 9000000 0 0\n").unwrap();
        assert_eq!(frame_time(&b, 0, RATE), Ok(1000));
        assert_eq!(frame_time(&b, 9, RATE), Ok(1000 + 9 * FRAME_NS));
        assert_eq!(frame_time(&b, 23, RATE), Ok(9_000_000 + 3 * FRAME_NS));
        for f in [10, 19, 30] {
            assert_eq!(frame_time(&b, f, RATE), Err(PcmError::Unstamped(f)));
        }
        assert_eq!(frame_time(&[], 0, RATE), Err(PcmError::Unstamped(0)));
        assert!(matches!(frame_time(&b, 0, 0), Err(PcmError::Param(_))));
    }

    #[test]
    fn the_lead_is_the_fullest_pipe() {
        let b = parse("0 1 0 0 100\n1 1 0 0 4096\n2 1 0 0 0\n").unwrap();
        assert_eq!(lead_ns(&b, 4, 44100), 23_219_954);
        assert_eq!(lead_ns(&b, 8, 44100), 11_609_977);
        assert_eq!(lead_ns(&[], 4, 44100), 0);
        assert_eq!(lead_ns(&b, 0, 44100), 0);
    }

    #[test]
    fn identical_aligned_captures_are_in_sync() {
        let a = noise(4000, 1);
        let blocks = paced(4000, 8, 7_000_000_000);
        let o = stamped_offset(&side(&a, &blocks), &side(&a, &blocks), SEARCH).unwrap();
        assert_eq!(o.content.frames, 0);
        assert_eq!((o.raw_ns, o.corrected_ns, o.late_ns), (0, 0, 0));
    }

    #[test]
    fn a_content_shift_on_the_same_clock_is_a_delay() {
        let a = noise(4000, 2);
        let mut b = vec![0; 100];
        b.extend_from_slice(&a[..3900]);
        let blocks = paced(4000, 8, 1_000_000);
        let o = stamped_offset(&side(&a, &blocks), &side(&b, &blocks), SEARCH).unwrap();
        assert_eq!(o.content.frames, 100);
        assert_eq!((o.raw_ns, o.corrected_ns), (100 * FRAME_NS, 100 * FRAME_NS));
        let o = stamped_offset(&side(&b, &blocks), &side(&a, &blocks), SEARCH).unwrap();
        assert_eq!(o.raw_ns, -100 * FRAME_NS);
    }

    #[test]
    fn a_later_record_is_a_delay() {
        let a = noise(4000, 3);
        let (early, late) = (paced(4000, 8, 1_000_000), paced(4000, 8, 6_000_000));
        let o = stamped_offset(&side(&a, &early), &side(&a, &late), SEARCH).unwrap();
        assert_eq!((o.content.frames, o.raw_ns), (0, 5_000_000));
    }

    #[test]
    fn the_search_starts_at_each_side_s_own_frame() {
        let a = noise(4000, 4);
        let mut b = vec![0; 3000];
        b.extend_from_slice(&a);
        let (ba, bb) = (paced(4000, 8, 0), paced(7000, 8, -3000 * FRAME_NS));
        let mut sb = side(&b, &bb);
        sb.from = 3000;
        let o = stamped_offset(&side(&a, &ba), &sb, SEARCH).unwrap();
        assert_eq!((o.content.frames, o.raw_ns), (0, 0));
        sb.from = 9000;
        assert!(matches!(
            stamped_offset(&side(&a, &ba), &sb, SEARCH),
            Err(PcmError::TooShort { have: 0, .. })
        ));
    }

    #[test]
    fn each_lead_is_taken_out_once_with_its_sign() {
        // A writer that counts frames once they are in the pipe plays them `lead` later than
        // its position says: its stamps run late by the lead, and the correction cancels it.
        let a = noise(4000, 5);
        let lead = 23_000_000;
        let (on_time, late) = (paced(4000, 8, 0), paced(4000, 8, lead));
        let mut sb = side(&a, &late);
        sb.lead_ns = lead;
        let o = stamped_offset(&side(&a, &on_time), &sb, SEARCH).unwrap();
        assert_eq!((o.raw_ns, o.corrected_ns), (lead, 0));
        let mut sa = side(&a, &late);
        sa.lead_ns = lead;
        let o = stamped_offset(&sa, &side(&a, &on_time), SEARCH).unwrap();
        assert_eq!((o.raw_ns, o.corrected_ns), (-lead, 0));
        let o = stamped_offset(&sa, &sb, SEARCH).unwrap();
        assert_eq!((o.raw_ns, o.corrected_ns), (0, 0));
    }

    #[test]
    fn the_lateness_of_the_blocks_used_is_reported() {
        let a = noise(4000, 6);
        let blocks = paced(4000, 8, 0);
        let mut slow = blocks.clone();
        // Frame 400, where the search window starts, sits in block 50.
        slow[50].late_ns = 700_000;
        slow[51].late_ns = 9_000_000;
        let o = stamped_offset(&side(&a, &blocks), &side(&a, &slow), SEARCH).unwrap();
        assert_eq!(o.late_ns, 700_000);
        let o = stamped_offset(&side(&a, &slow), &side(&a, &blocks), SEARCH).unwrap();
        assert_eq!(o.late_ns, 700_000);
    }

    #[test]
    fn a_frame_outside_the_record_is_an_error() {
        let a = noise(4000, 7);
        let short = paced(300, 8, 0);
        let full = paced(4000, 8, 0);
        assert_eq!(
            stamped_offset(&side(&a, &short), &side(&a, &full), SEARCH),
            Err(PcmError::Unstamped(400))
        );
        assert_eq!(
            stamped_offset(&side(&a, &full), &side(&a, &short), SEARCH),
            Err(PcmError::Unstamped(400))
        );
    }

    const TICK_NS: i64 = 1_000_000;

    fn shifted(mut blocks: Vec<Block>, from: usize, by_ns: i64) -> Vec<Block> {
        for b in &mut blocks[from..] {
            b.at_ns += by_ns;
        }
        blocks
    }

    fn span(blocks: &[Block], frames: Range<usize>) -> Window {
        window(blocks, frames, RATE, TICK_NS).unwrap()
    }

    #[test]
    fn a_steady_window_is_valid() {
        let w = span(&paced(4000, 100, 0), 1000..2000);
        assert_eq!(
            w,
            Window {
                blocks: 10,
                late_ns: 0,
                restarted: false
            }
        );
        assert!(w.valid(TICK_NS));
        assert_eq!(span(&paced(4000, 100, 0), 1050..1150).blocks, 2);
    }

    #[test]
    fn a_late_block_in_the_window_invalidates_it_above_the_bound_only() {
        let mut blocks = paced(4000, 100, 0);
        blocks[15].late_ns = 1_000_000;
        blocks[25].late_ns = 9_000_000;
        let w = span(&blocks, 1000..2000);
        assert_eq!(w.late_ns, 1_000_000);
        assert!(w.valid(1_000_000));
        assert!(!w.valid(999_999));
        blocks[19].late_ns = 1_000_001;
        assert!(!span(&blocks, 1000..2000).valid(1_000_000));
    }

    #[test]
    fn a_schedule_restart_inside_the_window_invalidates_it() {
        for by_ns in [TICK_NS + 1, -TICK_NS - 1, 50 * TICK_NS] {
            let w = span(&shifted(paced(4000, 100, 0), 15, by_ns), 1000..2000);
            assert!(w.restarted, "{by_ns} ns");
            assert!(!w.valid(TICK_NS));
        }
        let w = span(&shifted(paced(4000, 100, 0), 15, TICK_NS), 1000..2000);
        assert!(!w.restarted);
    }

    #[test]
    fn a_schedule_restart_outside_the_window_does_not_count() {
        for from in [5, 10, 20, 30] {
            let w = span(
                &shifted(paced(4000, 100, 0), from, 50 * TICK_NS),
                1000..2000,
            );
            assert!(w.valid(TICK_NS), "restart at block {from}: {w:?}");
        }
    }

    #[test]
    fn an_empty_window_is_not_valid() {
        let blocks = paced(4000, 100, 0);
        for frames in [5000..6000, 1000..1000] {
            let w = span(&blocks, frames.clone());
            assert_eq!(w.blocks, 0, "{frames:?}");
            assert!(!w.valid(TICK_NS));
        }
        assert!(!span(&[], 0..100).valid(TICK_NS));
        assert_eq!(
            window(&blocks, 0..100, 0, TICK_NS),
            Err(PcmError::Param("rate 0"))
        );
    }
}
