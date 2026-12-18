use std::sync::Arc;
use std::time::{Duration, Instant};

use melosik_core::{Clock, PlayerCommand};
use melosik_testkit::FakeClock;

use super::sync::{RATE, clocked};
use super::{Rig, raw_le, start};
use crate::EngineStatus;
use crate::timeline::Timeline;

const MS: fn(u64) -> Duration = Duration::from_millis;

fn track_ms(frames: u64) -> u64 {
    frames * 1000 / RATE
}

// Status: the packed word at its edges

#[test]
fn a_status_never_marked_reads_zero_whatever_the_time() {
    let s = EngineStatus::default();
    let t = Instant::now();
    assert_eq!(s.elapsed_now(t), 0);
    assert_eq!(s.elapsed_now(t + MS(1 << 31)), 0);
    assert_eq!(s.elapsed_ms(), 0);
}

#[test]
fn the_first_update_moves_on_one_ms_per_ms_from_its_own_instant() {
    let s = EngineStatus::default();
    let t = Instant::now();
    s.mark_elapsed(1_000, Some((t, 9_000)));
    assert_eq!(s.elapsed_now(t), 1_000, "the instant that sets the origin");
    assert_eq!(s.elapsed_now(t + MS(1)), 1_001);
    assert_eq!(s.elapsed_now(t + MS(2)), 1_002);
    assert_eq!(s.elapsed_now(t + MS(7_999)), 8_999);
    assert_eq!(s.elapsed_now(t + MS(8_000)), 9_000, "up to its bound");
    assert_eq!(s.elapsed_now(t + MS(8_001)), 9_000);
}

#[test]
fn a_stopped_first_update_leaves_the_clock_stopped_for_the_next_one_too() {
    let s = EngineStatus::default();
    let t = Instant::now();
    s.mark_elapsed(500, None);
    assert_eq!(s.elapsed_now(t + MS(100)), 500);
    s.mark_elapsed(600, Some((t + MS(100), 9_000)));
    assert_eq!(s.elapsed_now(t + MS(150)), 650);
    assert_eq!(s.elapsed_now(t + MS(100)), 600);
}

#[test]
fn elapsed_saturates_at_the_top_of_the_word_without_wrapping() {
    let s = EngineStatus::default();
    let t = Instant::now();
    s.mark_elapsed(u32::MAX - 3, Some((t, u32::MAX)));
    assert_eq!(s.elapsed_now(t + MS(3)), u32::MAX);
    assert_eq!(s.elapsed_now(t + MS(4)), u32::MAX);
    assert_eq!(s.elapsed_now(t + MS(1_000_000)), u32::MAX);
    assert_eq!(s.elapsed_ms(), u32::MAX - 3);

    s.mark_elapsed(u32::MAX, Some((t + MS(10), u32::MAX)));
    assert_eq!(s.elapsed_now(t + MS(500)), u32::MAX);
}

#[test]
fn a_bound_equal_to_the_position_or_below_it_gives_no_room() {
    let s = EngineStatus::default();
    let t = Instant::now();
    for limit in [0, 999, 1_000] {
        s.mark_elapsed(1_000, Some((t, limit)));
        assert_eq!(s.elapsed_now(t + MS(300)), 1_000, "limit {limit}");
    }
    s.mark_elapsed(1_000, Some((t, 1_001)));
    assert_eq!(s.elapsed_now(t + MS(300)), 1_001);
}

#[test]
fn a_read_half_a_clock_wrap_after_the_update_is_not_moved_on() {
    let s = EngineStatus::default();
    let t = Instant::now();
    s.mark_elapsed(0, Some((t, u32::MAX)));
    assert_eq!(s.elapsed_now(t + MS((1 << 31) - 1)), (1 << 31) - 1);
    // Past 2^31 ms, the difference reads as negative: a time taken as before the update.
    assert_eq!(s.elapsed_now(t + MS(1 << 31)), 0);
    assert_eq!(s.elapsed_now(t + MS((1 << 32) - 1)), 0);
    assert_eq!(s.elapsed_now(t + MS(1 << 32)), 0, "a whole wrap behind");
}

#[test]
fn an_update_taken_before_the_origin_reads_as_taken_at_it() {
    let s = EngineStatus::default();
    let t = Instant::now();
    s.mark_elapsed(100, Some((t + MS(50), 9_000)));
    s.mark_elapsed(200, Some((t, 9_000)));
    let r = s.elapsed_now(t + MS(60));
    assert!((200..=9_000).contains(&r), "{r}");
    assert_eq!(s.elapsed_ms(), 200);
}

// Timeline: what runs on with the clock, at its bounds

fn dbg(t: &Timeline) -> (bool, u64) {
    (t.running(), t.ahead())
}

#[test]
fn a_fresh_timeline_is_not_running_before_its_first_reading() {
    let t = Timeline::new();
    assert_eq!(dbg(&t), (false, 0));
}

#[test]
fn ahead_stops_exactly_at_the_silence_not_heard_yet() {
    let build = || {
        let mut t = Timeline::new();
        t.audio(100);
        t.silence(50);
        t.audio(100);
        t
    };
    let mut t = build();
    assert_eq!(t.elapsed(151), 99);
    assert_eq!(dbg(&t), (true, 1), "one frame short of the silence");
    let mut t = build();
    assert_eq!(t.elapsed(150), 100);
    assert_eq!(dbg(&t), (false, 0), "its first frame is the one heard");
    let mut t = build();
    assert_eq!(t.elapsed(101), 100);
    assert_eq!(dbg(&t), (false, 0), "inside it");
    let mut t = build();
    assert_eq!(t.elapsed(100), 100);
    assert_eq!(dbg(&t), (true, 100), "its last frame heard: audio again");
    let mut t = build();
    assert_eq!(t.elapsed(0), 200);
    assert_eq!(dbg(&t), (true, 0), "all heard");
}

#[test]
fn ahead_stops_exactly_at_the_skip_not_heard_yet() {
    let build = || {
        let mut t = Timeline::new();
        t.audio(100);
        t.skip(40);
        t.audio(100);
        t
    };
    let mut t = build();
    assert_eq!(t.elapsed(101), 99);
    assert_eq!(dbg(&t), (true, 1));
    let mut t = build();
    assert_eq!(
        t.elapsed(100),
        140,
        "the skip counts once its frame is heard"
    );
    assert_eq!(dbg(&t), (true, 100));
}

#[test]
fn a_reading_that_goes_back_is_not_running_and_leaves_no_room() {
    let mut t = Timeline::new();
    t.audio(1_000);
    assert_eq!(t.elapsed(100), 900);
    assert_eq!(dbg(&t), (true, 100));
    assert_eq!(t.elapsed(500), 900, "the delay grew");
    assert_eq!(dbg(&t), (false, 0));
    assert_eq!(t.elapsed(100), 900, "back to where it was");
    assert_eq!(dbg(&t), (true, 100), "equal is not behind");
    assert_eq!(t.elapsed(99), 901);
}

#[test]
fn a_delay_past_all_that_was_written_is_not_running() {
    let mut t = Timeline::new();
    t.audio(1_024);
    assert_eq!(t.elapsed(4_410), 0);
    assert_eq!(
        dbg(&t),
        (false, 0),
        "the output still plays what came before"
    );
    assert_eq!(t.elapsed(1_024), 0);
    assert_eq!(dbg(&t), (true, 1_024), "the first frame");
}

#[test]
fn a_new_track_is_not_running_until_its_first_frame_is_heard() {
    let build = || {
        let mut t = Timeline::new();
        t.audio(500);
        t.restart();
        t.audio(100);
        t
    };
    let mut t = build();
    assert_eq!(t.elapsed(101), 0);
    assert_eq!(dbg(&t), (false, 0), "still the end of the last track");
    let mut t = build();
    assert_eq!(t.elapsed(100), 0);
    assert_eq!(dbg(&t), (true, 100), "the first frame");
    let mut t = build();
    assert_eq!(t.elapsed(99), 1);
    assert_eq!(dbg(&t), (true, 99));
}

#[test]
fn running_and_ahead_follow_a_restart_in_the_middle_of_a_silence() {
    let mut t = Timeline::new();
    t.audio(100);
    t.silence(50);
    assert_eq!(t.elapsed(0), 100);
    t.restart();
    t.audio(10);
    assert_eq!(t.elapsed(10), 0);
    assert_eq!(dbg(&t), (true, 10));
    assert_eq!(t.elapsed(0), 10);
    assert_eq!(dbg(&t), (true, 0));
}

// Engine: elapsed read through the clock

/// A fake output that drains as the fake clock moves: 10 ms is exactly 441 frames, so no
/// rounding blurs what the figures are compared with.
struct Bench {
    r: Rig,
    clock: Arc<FakeClock>,
    held: u64,
    /// Track position, in frames, of what the output holds up to and including each frame.
    pos: Vec<u64>,
    reads: Vec<(Instant, u32)>,
    /// Frames of skips asked for: the position moves by them once heard, written or not.
    skipped: u64,
}

const CHUNK: u64 = 1_024;
const TEN_MS: u64 = 441;

/// Frames count up from 1 in both channels, and silence is zero: the value of a frame is its
/// place in the track, so what the output holds says where the track is.
fn counting(frames: usize) -> Vec<u8> {
    (0..frames)
        .flat_map(|i| {
            let v = ((i + 1) as u16).to_le_bytes();
            [v[0], v[1], v[0], v[1]]
        })
        .collect()
}

impl Bench {
    fn new(frames: usize) -> Self {
        let (mut r, clock) = clocked(0);
        r.stream(start(raw_le(), true), &counting(frames), false);
        Self {
            r,
            clock,
            held: 0,
            pos: Vec::new(),
            reads: Vec::new(),
            skipped: 0,
        }
    }

    /// Reports the output holding one more chunk than the engine can write, so that a short
    /// write only makes the delay larger than it is.
    fn step(&mut self) -> usize {
        self.r.out.with(|o| o.delay = self.held + CHUNK);
        self.r.engine.step();
        let out = self.r.out.samples();
        let frames = out.len() / 2;
        assert!(frames - self.pos.len() <= CHUNK as usize);
        let before = self.pos.len();
        let mut last = self.pos.last().copied().unwrap_or(0);
        for k in before..frames {
            let v = u64::from((out[2 * k] >> 16) as u16);
            if v != 0 {
                last = v;
            }
            self.pos.push(last);
        }
        self.held += (frames - before) as u64;
        self.read();
        frames - before
    }

    fn advance_10ms(&mut self) {
        self.clock.advance(MS(10));
        self.held = self.held.saturating_sub(TEN_MS);
        self.read();
    }

    /// Track position, in frames, of the frame heard now.
    fn heard(&self) -> u64 {
        let h = self.pos.len() as u64 - self.held.min(self.pos.len() as u64);
        h.checked_sub(1).map_or(0, |k| self.pos[k as usize])
    }

    fn read(&mut self) {
        let t = self.clock.monotonic();
        self.reads.push((t, self.r.status.elapsed_now(t)));
    }

    fn last(&self) -> u32 {
        self.reads.last().map_or(0, |r| r.1)
    }
}

struct Rng(u64);

impl Rng {
    fn below(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % n
    }
}

/// One random move of the engine, the clock, the commands or the output delay.
fn act(b: &mut Bench, rng: &mut Rng, jumped: &mut bool) {
    match rng.below(13) {
        0..=3 => {
            b.step();
        }
        4..=6 => b.advance_10ms(),
        7 => {
            for _ in 0..=rng.below(40) {
                b.advance_10ms();
            }
        }
        8 => b.r.cmd(PlayerCommand::Pause),
        9 => b.r.cmd(PlayerCommand::Unpause { at: None }),
        10 => b.r.cmd(PlayerCommand::PauseFor(MS(5 + rng.below(40)))),
        11 => {
            let ms = 1 + rng.below(100);
            b.skipped += ms * 45;
            b.r.cmd(PlayerCommand::Skip(MS(ms)));
        }
        _ => {
            b.held += rng.below(3_000);
            *jumped = true;
        }
    }
}

/// Runs one seeded sequence; calls `seen(move, previous reading, reading, jumped)` after each move.
fn run(seed: u64, mut seen: impl FnMut(&Bench, usize, u32, bool)) {
    let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    let mut b = Bench::new(60_000);
    let (mut jumped, mut prev) = (false, 0);
    for n in 0..300 {
        act(&mut b, &mut rng, &mut jumped);
        seen(&b, n, prev, jumped);
        prev = b.last();
    }
}

#[test]
fn elapsed_stays_under_the_audio_written_and_heard_whatever_the_moves() {
    let mut progressed = 0;
    for seed in 1..=48u64 {
        let mut prev_update = 0;
        let mut last = 0;
        run(seed, |b, n, prev, jumped| {
            let (now, update) = (b.last(), b.r.status.elapsed_ms());
            let at = format!("seed {seed} move {n}");
            assert!(
                update >= prev_update,
                "{at}: update {prev_update} -> {update}"
            );
            assert!(now >= update, "{at}: {now} below the last update {update}");
            assert!(now >= prev, "{at}: reading {prev} -> {now}");
            let written = b.pos.last().copied().unwrap_or(0);
            assert!(
                u64::from(now) <= track_ms(written + b.skipped) + 1,
                "{at}: {now} ms past the {written} frames written"
            );
            if !jumped {
                let heard = b.heard() + b.skipped;
                assert!(
                    u64::from(now) <= track_ms(heard) + 1,
                    "{at}: {now} ms past the {heard} frames heard"
                );
            }
            (prev_update, last) = (update, now);
        });
        progressed += u64::from(last > 0);
    }
    assert!(progressed >= 40, "only {progressed} runs got anywhere");
}

/// A stall drains the output while the clock runs the reading on to the end of what was
/// written; a timed pause or a skip then writes no audio, and the delay read next still
/// holds the frame the fake output reports beyond what it plays.
#[test]
fn a_reading_never_steps_back_after_a_stall_a_timed_pause_and_a_skip() {
    for (seed, upto) in [(12, 14), (2, 216), (22, 7)] {
        run(seed, |b, n, prev, _| {
            if n <= upto {
                assert!(
                    b.last() >= prev,
                    "seed {seed} move {n}: {prev} -> {}",
                    b.last()
                );
            }
        });
    }
}
