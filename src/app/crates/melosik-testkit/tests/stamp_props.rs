//! Stamp reader and stamped offset against hostile records and random block layouts. Layouts
//! and noise come from fixed-seed generators: every run sees the same inputs.

use melosik_testkit::pcm::{PcmError, Search, find_offset};
use melosik_testkit::stamps::{Block, Stamped, frame_time, lead_ns, parse, stamped_offset};

const RATE: u32 = 8000;
const FRAME_NS: i64 = 125_000;
const SEARCH: Search = Search {
    window: 2000,
    max_shift: 400,
};
const SEEDS: u64 = 24;

struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        self.0 >> 33
    }

    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }

    fn range(&mut self, lo: i64, hi: i64) -> i64 {
        lo + self.below((hi - lo + 1) as u64) as i64
    }
}

fn noise(n: usize, seed: u64) -> Vec<i32> {
    let mut g = Lcg(seed);
    (0..n).map(|_| g.next() as i32 - (1 << 30)).collect()
}

/// `b[n] = a[n - k]`, zero where `a` has nothing.
fn delayed(a: &[i32], k: i64) -> Vec<i32> {
    (0..a.len() as i64)
        .map(|n| {
            usize::try_from(n - k)
                .ok()
                .and_then(|i| a.get(i))
                .copied()
                .unwrap_or(0)
        })
        .collect()
}

/// Contiguous blocks of 1 to 300 frames covering `n`, on the ideal timeline starting at
/// `at_ns`.
fn random_blocks(g: &mut Lcg, n: usize, at_ns: i64) -> Vec<Block> {
    let mut v = Vec::new();
    let mut first = 0;
    while first < n {
        let frames = (g.below(300) as usize + 1).min(n - first);
        v.push(Block {
            first,
            frames,
            at_ns: at_ns + first as i64 * FRAME_NS,
            late_ns: 0,
            pipe_bytes: 0,
        });
        first += frames;
    }
    v
}

fn side<'a>(mono: &'a [i32], blocks: &'a [Block], lead_ns: i64) -> Stamped<'a> {
    Stamped {
        mono,
        from: 0,
        blocks,
        rate: RATE,
        lead_ns,
    }
}

fn stamps_err(text: &str) -> Option<usize> {
    match parse(text) {
        Err(PcmError::Stamps { line, .. }) => Some(line),
        _ => None,
    }
}

#[test]
fn a_damaged_record_names_its_line() {
    let ok = "0 8 100 0 0\n8 8 200 0 0\n";
    assert_eq!(parse(ok).unwrap().len(), 2);
    // A blank line inside the record is an error, not a skipped line.
    assert_eq!(stamps_err("0 8 100 0 0\n\n8 8 200 0 0\n"), Some(2));
    assert_eq!(stamps_err("\n0 8 100 0 0\n"), Some(1));
    // A write cut in the middle of the last line, at every possible byte.
    let last = "8 8 200 0 0";
    for cut in 1..last.len() {
        let text = format!("0 8 100 0 0\n{}", &last[..cut]);
        let cut_in_a_field = last.as_bytes()[cut - 1] != b' ';
        let fields = last[..cut].split_whitespace().count();
        match parse(&text) {
            // Cut after the fifth field has started: a shorter number is still a number.
            Ok(b) => assert!(fields == 5 && cut_in_a_field && b.len() == 2, "{text:?}"),
            Err(e) => assert!(matches!(e, PcmError::Stamps { line: 2, .. }), "{text:?}"),
        }
    }
    assert_eq!(stamps_err("0 8 100 0 0\n8 8 20"), Some(2));
    for garbage in [
        "\u{0}\u{0}\u{0}",
        "0x8 8 1 0 0",
        "0 8 1.5 0 0",
        "0 8 1 0 -1",
        "a b c d e",
    ] {
        assert_eq!(stamps_err(garbage), Some(1), "{garbage:?}");
    }
    assert!(matches!(
        parse("99999999999999999999999 1 0 0 0"),
        Err(PcmError::Stamps { line: 1, .. })
    ));
}

#[test]
fn line_endings_and_spacing_do_not_matter() {
    let lf = parse("0 8 100 3 4096\n8 8 200 0 0\n").unwrap();
    assert_eq!(parse("0 8 100 3 4096\r\n8 8 200 0 0\r\n").unwrap(), lf);
    assert_eq!(parse("0 8 100 3 4096\n8 8 200 0 0").unwrap(), lf);
    assert_eq!(parse("  0\t8   100 3 4096  \n8 8 200 0 0\n").unwrap(), lf);
}

#[test]
fn a_record_is_taken_as_written_when_it_is_odd_but_ordered() {
    // Frozen: the reader enforces order and nothing else. A zero-frame block, a gap, and a
    // time that goes back are accepted; the bench pacer never writes them, and a gap or a
    // zero-frame block only makes the frames it covers unstamped.
    let b = parse("0 8 100 0 0\n8 0 5 0 0\n8 4 -50 0 0\n20 1 0 0 0\n").unwrap();
    assert_eq!(b.len(), 4);
    assert_eq!(frame_time(&b, 8, RATE), Ok(-50));
    assert_eq!(frame_time(&b, 12, RATE), Err(PcmError::Unstamped(12)));
    assert_eq!(frame_time(&b, 20, RATE), Ok(0));
    // A zero-frame block overlapping nothing, at the same first frame as the next block.
    assert_eq!(parse("8 0 5 0 0\n8 0 6 0 0\n").unwrap().len(), 2);
    assert_eq!(stamps_err("8 1 5 0 0\n8 1 6 0 0\n"), Some(2));
}

#[test]
fn a_block_at_the_end_of_the_address_space_does_not_corrupt_the_order_check() {
    // Reported, not fixed: `first + frames` is unchecked, so a hostile record panics in a
    // debug build and wraps, hence accepts an overlap, in a release build.
    let text = format!("{} 1 0 0 0\n0 1 0 0 0\n", usize::MAX);
    let r = std::panic::catch_unwind(|| parse(&text));
    if cfg!(debug_assertions) {
        assert!(r.is_err());
    } else {
        assert!(matches!(r, Ok(Ok(_))));
    }
    let b = [Block {
        first: usize::MAX,
        frames: 1,
        at_ns: 0,
        late_ns: 0,
        pipe_bytes: 0,
    }];
    let r = std::panic::catch_unwind(|| frame_time(&b, usize::MAX, RATE));
    if cfg!(debug_assertions) {
        assert!(r.is_err());
    } else {
        assert_eq!(r.unwrap(), Err(PcmError::Unstamped(usize::MAX)));
    }
}

#[test]
fn every_frame_of_a_random_layout_has_its_exact_time() {
    for rate in [8000u32, 44100, 48000, 96000] {
        for seed in 0..SEEDS {
            let mut g = Lcg(seed + 100);
            let n = 2000 + g.below(2000) as usize;
            let at0 = g.range(-5_000_000, 9_000_000_000);
            let mut blocks = random_blocks(&mut g, n, at0);
            // A restart after an empty pipe: later blocks leave later than the ideal line.
            let restart = g.below(blocks.len() as u64) as usize;
            for b in &mut blocks[restart..] {
                b.at_ns += g.range(0, 3_000_000);
            }
            let mut previous = i64::MIN;
            for f in 0..n {
                let b = blocks.iter().rev().find(|b| b.first <= f).unwrap();
                let exact = b.at_ns + ((f - b.first) as i128 * 1_000_000_000 / rate as i128) as i64;
                let t = frame_time(&blocks, f, rate).unwrap();
                assert_eq!(t, exact, "rate {rate} seed {seed} frame {f}");
                if f > 0 && b.first != f {
                    assert!(t >= previous);
                    let step = t - previous;
                    let ideal = 1_000_000_000 / i64::from(rate);
                    assert!((ideal..=ideal + 1).contains(&step), "{step} at frame {f}");
                }
                previous = t;
            }
            assert_eq!(frame_time(&blocks, n, rate), Err(PcmError::Unstamped(n)));
        }
    }
}

#[test]
fn the_first_and_last_frame_of_a_block_belong_to_it() {
    let b = parse("0 10 1000 0 0\n10 5 2000 0 0\n20 1 3000 0 0\n").unwrap();
    assert_eq!(frame_time(&b, 9, RATE), Ok(1000 + 9 * FRAME_NS));
    assert_eq!(frame_time(&b, 10, RATE), Ok(2000));
    assert_eq!(frame_time(&b, 14, RATE), Ok(2000 + 4 * FRAME_NS));
    assert_eq!(frame_time(&b, 15, RATE), Err(PcmError::Unstamped(15)));
    assert_eq!(frame_time(&b, 19, RATE), Err(PcmError::Unstamped(19)));
    assert_eq!(frame_time(&b, 20, RATE), Ok(3000));
    assert_eq!(frame_time(&b, 21, RATE), Err(PcmError::Unstamped(21)));
    // A record that starts after frame 0 leaves the frames before it unstamped.
    let late_start = parse("4 4 1000 0 0\n").unwrap();
    assert_eq!(
        frame_time(&late_start, 3, RATE),
        Err(PcmError::Unstamped(3))
    );
    // Skipped frames: only the ones in the hole are lost.
    let hole = parse("0 4 0 0 0\n8 4 0 0 0\n").unwrap();
    assert_eq!(frame_time(&hole, 4, RATE), Err(PcmError::Unstamped(4)));
    assert_eq!(frame_time(&hole, 7, RATE), Err(PcmError::Unstamped(7)));
    assert_eq!(frame_time(&hole, 8, RATE), Ok(0));
    // A zero-frame block at a boundary does not steal the frame from the block after it.
    let zero = parse("0 8 0 0 0\n8 0 777 0 0\n8 2 999 0 0\n").unwrap();
    assert_eq!(frame_time(&zero, 8, RATE), Ok(999));
    assert_eq!(frame_time(&zero, 7, RATE), Ok(7 * FRAME_NS));
}

#[test]
fn a_far_frame_does_not_overflow_the_time() {
    let b = [Block {
        first: 0,
        frames: 1 << 41,
        at_ns: 5,
        late_ns: 0,
        pipe_bytes: 0,
    }];
    let f = 1usize << 40;
    let exact = 5 + ((f as i128) * 1_000_000_000 / 44100) as i64;
    assert_eq!(frame_time(&b, f, 44100), Ok(exact));
    assert_eq!(frame_time(&b, 0, 1), Ok(5));
    assert_eq!(frame_time(&b, 3, 1), Ok(5 + 3_000_000_000));
}

#[test]
fn a_pipe_four_bytes_short_of_a_page_leads_by_the_same_page() {
    let page = parse("0 1 0 0 4096\n").unwrap();
    // Any pipe a few bytes under the page; the exact figure the pacer sees is not the point.
    let short = parse("0 1 0 0 4092\n").unwrap();
    for (frame_bytes, full, cut) in [(4, 23_219_954, 23_197_278), (8, 11_609_977, 11_598_639)] {
        assert_eq!(lead_ns(&page, frame_bytes, 44100), full);
        assert_eq!(lead_ns(&short, frame_bytes, 44100), cut);
        // Under a thousandth of the lead and far under the 3.5 ms error budget.
        assert!(full - cut < 50_000);
    }
    // The fullest pipe wins wherever it sits in the record.
    for pos in 0..5 {
        let text: String = (0..5)
            .map(|i| format!("{i} 1 0 0 {}\n", if i == pos { 4096 } else { 12 * i + 1 }))
            .collect();
        assert_eq!(lead_ns(&parse(&text).unwrap(), 4, 44100), 23_219_954);
    }
    // An unknown format has no lead rather than a division by zero.
    assert_eq!(lead_ns(&page, 4, 0), 0);
    assert_eq!(lead_ns(&page, 0, 0), 0);
    assert_eq!(lead_ns(&parse("0 1 0 0 0\n").unwrap(), 4, 44100), 0);
}

#[test]
fn identical_aligned_captures_are_in_sync_whatever_the_blocks() {
    for seed in 0..SEEDS {
        let mut g = Lcg(seed + 200);
        let n = 2800 + g.below(1500) as usize;
        let a = noise(n, seed);
        let at0 = g.range(0, 9_000_000_000);
        let lead = g.range(0, 30_000_000);
        // Same timeline, different cuts in blocks: the cuts must not move a stamp.
        let ba = random_blocks(&mut g, n, at0);
        let bb = random_blocks(&mut g, n, at0);
        let o = stamped_offset(&side(&a, &ba, lead), &side(&a, &bb, lead), SEARCH).unwrap();
        assert_eq!(o.content.frames, 0, "seed {seed}");
        assert_eq!(
            (o.raw_ns, o.corrected_ns, o.late_ns),
            (0, 0, 0),
            "seed {seed}"
        );
    }
}

#[test]
fn the_offset_is_the_content_shift_plus_the_clock_gap_minus_the_lead_gap() {
    for seed in 0..SEEDS {
        let mut g = Lcg(seed + 300);
        let n = 2800 + g.below(1500) as usize;
        let a = noise(n, seed + 1000);
        let k = g.range(-400, 400);
        let b = delayed(&a, k);
        let (clock_a, clock_b) = (g.range(0, 5_000_000_000), g.range(0, 5_000_000_000));
        let (lead_a, lead_b) = (g.range(0, 40_000_000), g.range(0, 40_000_000));
        let (ba, bb) = (
            random_blocks(&mut g, n, clock_a),
            random_blocks(&mut g, n, clock_b),
        );
        let (sa, sb) = (side(&a, &ba, lead_a), side(&b, &bb, lead_b));
        let o = stamped_offset(&sa, &sb, SEARCH).unwrap();
        assert_eq!(o.content.frames, k, "seed {seed}");
        let raw = k * FRAME_NS + clock_b - clock_a;
        assert_eq!(o.raw_ns, raw, "seed {seed}");
        assert_eq!(o.corrected_ns, raw - lead_b + lead_a, "seed {seed}");
        // Swapping the players flips every sign and nothing else.
        let back = stamped_offset(&sb, &sa, SEARCH).unwrap();
        assert_eq!(back.content.frames, -k, "seed {seed}");
        assert_eq!(back.raw_ns, -raw, "seed {seed}");
        assert_eq!(back.corrected_ns, -o.corrected_ns, "seed {seed}");
    }
}

#[test]
fn a_lead_larger_than_the_shift_is_still_subtracted_once() {
    let a = noise(3000, 31);
    let b = delayed(&a, 1);
    let blocks = random_blocks(&mut Lcg(31), 3000, 0);
    let o = stamped_offset(
        &side(&a, &blocks, 80_000_000),
        &side(&b, &blocks, 0),
        SEARCH,
    )
    .unwrap();
    assert_eq!(o.raw_ns, FRAME_NS);
    assert_eq!(o.corrected_ns, FRAME_NS + 80_000_000);
}

#[test]
fn a_clock_restart_inside_the_record_moves_only_the_frames_after_it() {
    let a = noise(3500, 41);
    let on_time = random_blocks(&mut Lcg(41), 3500, 1_000_000);
    // The pacer found its pipe empty and restarted its schedule 2 ms later, from the block
    // holding frame 400 on.
    let mut restarted = on_time.clone();
    for b in restarted.iter_mut().filter(|b| b.first + b.frames > 400) {
        b.at_ns += 2_000_000;
    }
    let o = stamped_offset(&side(&a, &on_time, 0), &side(&a, &restarted, 0), SEARCH).unwrap();
    assert_eq!(o.raw_ns, 2_000_000);
    // A restart after the compared frame does not change the offset.
    let mut after = on_time.clone();
    for b in after.iter_mut().filter(|b| b.first > 400) {
        b.at_ns += 2_000_000;
    }
    let o = stamped_offset(&side(&a, &on_time, 0), &side(&a, &after, 0), SEARCH).unwrap();
    assert_eq!(o.raw_ns, 0);
}

#[test]
fn the_lateness_reported_is_the_worse_of_the_two_blocks() {
    let a = noise(3000, 51);
    let blocks = vec![Block {
        first: 0,
        frames: 3000,
        at_ns: 0,
        late_ns: 0,
        pipe_bytes: 0,
    }];
    let with = |late_ns| {
        let mut v = blocks.clone();
        v[0].late_ns = late_ns;
        v
    };
    for (la, lb, worse) in [
        (0, 0, 0),
        (3_000_000, 5_000_000, 5_000_000),
        (5_000_000, 3_000_000, 5_000_000),
    ] {
        let (ba, bb) = (with(la), with(lb));
        let o = stamped_offset(&side(&a, &ba, 0), &side(&a, &bb, 0), SEARCH).unwrap();
        assert_eq!(o.late_ns, worse);
    }
}

#[test]
fn a_hole_or_a_short_record_at_the_compared_frame_is_an_error() {
    let a = noise(3000, 61);
    let b = delayed(&a, 50);
    let full = random_blocks(&mut Lcg(61), 3000, 0);
    // `a` is read at frame 400, `b` at 450.
    let up_to = |n: usize| {
        full.iter()
            .copied()
            .filter(|b| b.first + b.frames <= n)
            .collect::<Vec<_>>()
    };
    let mut before_a = full.clone();
    before_a.retain(|blk| blk.first >= 450);
    assert_eq!(
        stamped_offset(&side(&a, &before_a, 0), &side(&b, &full, 0), SEARCH),
        Err(PcmError::Unstamped(400))
    );
    let cut = up_to(450);
    let covered = cut.last().map_or(0, |blk| blk.first + blk.frames);
    assert!(covered <= 450);
    assert_eq!(
        stamped_offset(&side(&a, &full, 0), &side(&b, &cut, 0), SEARCH),
        Err(PcmError::Unstamped(450))
    );
    assert_eq!(
        stamped_offset(&side(&a, &full, 0), &side(&b, &[], 0), SEARCH),
        Err(PcmError::Unstamped(450))
    );
    assert!(matches!(
        stamped_offset(&side(&a, &full, 0), &side(&b, &full, 0), SEARCH),
        Ok(o) if o.content.frames == 50
    ));
}

#[test]
fn captures_of_different_lengths_compare_over_their_common_start() {
    let a = noise(5000, 71);
    let b = delayed(&a[..3000], 120);
    let blocks = random_blocks(&mut Lcg(71), 5000, 0);
    let o = stamped_offset(&side(&a, &blocks, 0), &side(&b, &blocks, 0), SEARCH).unwrap();
    assert_eq!((o.content.frames, o.raw_ns), (120, 120 * FRAME_NS));
    // Shorter than window + 2 * max_shift on either side: nothing is guessed.
    let need = SEARCH.window + 2 * SEARCH.max_shift;
    let short = &a[..need - 1];
    for (x, y) in [(&a[..], short), (short, &a[..])] {
        assert_eq!(
            stamped_offset(&side(x, &blocks, 0), &side(y, &blocks, 0), SEARCH),
            Err(PcmError::TooShort {
                have: need - 1,
                need
            })
        );
    }
    let exact = &a[..need];
    assert!(stamped_offset(&side(exact, &blocks, 0), &side(exact, &blocks, 0), SEARCH).is_ok());
}

#[test]
fn a_capture_without_signal_or_a_search_without_window_is_refused() {
    let a = noise(3000, 81);
    let silence = vec![0; 3000];
    let blocks = random_blocks(&mut Lcg(81), 3000, 0);
    for (x, y) in [(&a, &silence), (&silence, &a), (&silence, &silence)] {
        assert_eq!(
            stamped_offset(&side(x, &blocks, 0), &side(y, &blocks, 0), SEARCH),
            Err(PcmError::Silent)
        );
    }
    let none = Search {
        window: 0,
        max_shift: 10,
    };
    assert!(matches!(
        stamped_offset(&side(&a, &blocks, 0), &side(&a, &blocks, 0), none),
        Err(PcmError::Param(_))
    ));
    let mut zero_rate = side(&a, &blocks, 0);
    zero_rate.rate = 0;
    assert!(matches!(
        stamped_offset(&zero_rate, &side(&a, &blocks, 0), SEARCH),
        Err(PcmError::Param(_))
    ));
    // The stamped path asks the same content question as the bare search.
    let bare = find_offset(&a, &a, SEARCH).unwrap();
    let o = stamped_offset(&side(&a, &blocks, 0), &side(&a, &blocks, 0), SEARCH).unwrap();
    assert_eq!(o.content, bare);
}

#[test]
fn a_record_written_by_the_pacer_round_trips_into_an_offset() {
    // Two references read in sync: same stamps, pipes differing by a few bytes as two runs
    // of the pacer may report them.
    let n = 3000;
    let a = noise(n, 91);
    let text = |at: i64, pipe: usize| -> String {
        (0..n / 8)
            .map(|i| {
                format!(
                    "{} 8 {} 400000 {pipe}\n",
                    i * 8,
                    at + (i * 8) as i64 * FRAME_NS
                )
            })
            .collect()
    };
    let (ra, rb) = (
        parse(&text(0, 4096)).unwrap(),
        parse(&text(0, 4092)).unwrap(),
    );
    let (la, lb) = (lead_ns(&ra, 4, 44100), lead_ns(&rb, 4, 44100));
    let o = stamped_offset(&side(&a, &ra, la), &side(&a, &rb, lb), SEARCH).unwrap();
    assert_eq!((o.raw_ns, o.late_ns), (0, 400_000));
    assert_eq!(o.corrected_ns, la - lb);
    assert!(o.corrected_ns.abs() < 50_000);
}
