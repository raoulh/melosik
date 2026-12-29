#![allow(clippy::unwrap_used)]

use super::*;

fn ms(ms: u64) -> Duration {
    Duration::from_millis(ms)
}

fn frame(start_ms: u64, draw_ms: u64) -> Frame {
    Frame {
        start: ms(start_ms),
        draw: ms(draw_ms),
        wait: ms(2),
    }
}

/// `count` frames, the first at `from` and then one every `gap`.
fn series(tally: &mut Tally, from: u64, gap: u64, count: u64) {
    for i in 0..count {
        tally.add(frame(from + i * gap, 10));
    }
}

#[track_caller]
fn assert_near(value: Option<f64>, wanted: f64) {
    let value = value.unwrap();
    assert!((value - wanted).abs() < 1e-9, "{value} instead of {wanted}");
}

#[test]
fn an_empty_interval_has_no_figure() {
    assert_eq!(Tally::default().take(), Summary::default());
}

#[test]
fn two_runs_give_their_weighted_mean_and_the_slowest() {
    let mut tally = Tally::default();
    // 10 gaps of 20 ms at 50 fps, then 20 gaps of 40 ms at 25 fps: 30 frames in one second.
    series(&mut tally, 1000, 20, 11);
    series(&mut tally, 5000, 40, 21);
    let summary = tally.take();
    assert_eq!((summary.frames, summary.moving, summary.runs), (32, 30, 2));
    assert_near(summary.fps, 30.0);
    assert_near(summary.min_fps, 25.0);
    assert_near(summary.wait_mean_ms, 2.0);
}

#[test]
fn a_lone_frame_counts_but_gives_no_rate() {
    let mut tally = Tally::default();
    tally.add(frame(1000, 7));
    let summary = tally.take();
    assert_eq!((summary.frames, summary.moving, summary.runs), (1, 0, 0));
    assert_eq!((summary.fps, summary.min_fps), (None, None));
    assert_near(summary.draw_p95_ms, 7.0);
    assert_near(summary.draw_max_ms, 7.0);
}

#[test]
fn a_run_takes_five_frames_in_motion() {
    let mut tally = Tally::default();
    series(&mut tally, 1000, 20, 5);
    assert_eq!(tally.take().runs, 0);
    series(&mut tally, 5000, 20, 6);
    let summary = tally.take();
    assert_eq!((summary.runs, summary.moving), (1, 5));
}

#[test]
fn a_hundred_milliseconds_end_a_motion() {
    let mut tally = Tally::default();
    series(&mut tally, 0, 99, 6);
    assert_eq!(tally.take().runs, 1);
    series(&mut tally, 5000, 100, 6);
    assert_eq!(tally.take().runs, 0);
}

#[test]
fn a_long_frame_slows_its_run_and_shows_in_the_longest() {
    let mut tally = Tally::default();
    // 38 frames of 10 ms and two long ones: the 38th of 40 is still a short one.
    series(&mut tally, 0, 20, 19);
    tally.add(frame(380, 85));
    tally.add(frame(470, 60));
    series(&mut tally, 550, 20, 19);
    let summary = tally.take();
    assert_eq!((summary.frames, summary.moving, summary.runs), (40, 39, 1));
    // From 0 to 910 ms.
    assert_near(summary.fps, 39.0 / 0.91);
    assert_near(summary.draw_p95_ms, 10.0);
    assert_near(summary.draw_max_ms, 85.0);
}

#[test]
fn the_percentile_is_the_nearest_rank() {
    let mut tally = Tally::default();
    for i in (1..=100).rev() {
        tally.add(frame(i * 1000, i));
    }
    assert_near(tally.take().draw_p95_ms, 95.0);
    for i in 1..=21 {
        tally.add(frame(i * 1000, i));
    }
    assert_near(tally.take().draw_p95_ms, 20.0);
}

#[test]
fn drawing_times_are_kept_to_a_tenth_of_a_millisecond() {
    let mut tally = Tally::default();
    tally.add(Frame {
        draw: Duration::from_micros(12_349),
        ..frame(0, 0)
    });
    tally.add(Frame {
        draw: Duration::from_micros(12_350),
        ..frame(1000, 0)
    });
    let summary = tally.take();
    assert_near(summary.draw_p95_ms, 12.4);
    assert_near(tally_of(12_349).draw_max_ms, 12.3);
}

fn tally_of(draw_us: u64) -> Summary {
    let mut tally = Tally::default();
    tally.add(Frame {
        draw: Duration::from_micros(draw_us),
        ..frame(0, 0)
    });
    tally.take()
}

#[test]
fn a_run_cut_by_the_interval_gives_its_rate_on_both_sides() {
    let mut tally = Tally::default();
    series(&mut tally, 0, 20, 11);
    let before = tally.take();
    // Its first frame starts 40 ms after the last one of the previous interval.
    series(&mut tally, 240, 40, 10);
    let after = tally.take();
    assert_eq!((before.frames, before.moving, before.runs), (11, 10, 1));
    assert_near(before.fps, 50.0);
    assert_eq!((after.frames, after.moving, after.runs), (10, 10, 1));
    assert_near(after.fps, 25.0);
}

#[test]
fn a_part_of_a_cut_run_that_is_too_short_gives_no_rate() {
    let mut tally = Tally::default();
    series(&mut tally, 0, 20, 11);
    assert_eq!(tally.take().runs, 1);
    series(&mut tally, 220, 20, 4);
    let after = tally.take();
    assert_eq!((after.frames, after.moving, after.fps), (4, 0, None));
}

#[test]
fn frames_of_one_instant_give_no_infinite_rate() {
    let mut tally = Tally::default();
    series(&mut tally, 0, 0, 8);
    let summary = tally.take();
    assert_eq!((summary.fps, summary.min_fps), (None, None));
}

#[test]
fn the_recorder_gives_each_frame_once() {
    let recorder = Recorder::new(Instant::now());
    let mut tally = Tally::default();
    for i in 0..6 {
        recorder.record(frame(i * 20, 5));
    }
    recorder.drain(&mut tally);
    recorder.drain(&mut tally);
    let summary = tally.take();
    assert_eq!((summary.frames, summary.missed), (6, 0));
    assert_near(summary.fps, 50.0);
    assert_near(summary.draw_max_ms, 5.0);
    assert_near(summary.wait_mean_ms, 2.0);
}

#[test]
fn a_full_recorder_counts_what_it_misses_then_starts_again() {
    let recorder = Recorder::new(Instant::now());
    let mut tally = Tally::default();
    let capacity = u32::try_from(CAPACITY).unwrap();
    for i in 0..capacity + 3 {
        recorder.record(frame(u64::from(i) * 1000, 5));
    }
    recorder.drain(&mut tally);
    let summary = tally.take();
    assert_eq!((summary.frames, summary.missed), (capacity, 3));
    recorder.record(frame(0, 5));
    recorder.drain(&mut tally);
    let summary = tally.take();
    assert_eq!((summary.frames, summary.missed), (1, 0));
}

#[test]
fn a_time_out_of_range_is_bounded() {
    let recorder = Recorder::new(Instant::now());
    let mut tally = Tally::default();
    recorder.record(Frame {
        start: Duration::MAX,
        draw: Duration::MAX,
        wait: Duration::MAX,
    });
    recorder.drain(&mut tally);
    // 2^32 microseconds, the most a slot holds.
    assert_near(tally.take().draw_max_ms, 4_294_967.2);
}

#[test]
fn a_reader_on_another_thread_counts_every_frame_once() {
    const FRAMES: u32 = 50_000;
    let recorder = Recorder::new(Instant::now());
    let mut tally = Tally::default();
    std::thread::scope(|scope| {
        let writer = scope.spawn(|| {
            for i in 0..FRAMES {
                recorder.record(Frame {
                    draw: Duration::from_micros(u64::from(i) * 100),
                    ..frame(u64::from(i), 0)
                });
            }
        });
        // Bounded by the writer, not by the total: a lost frame must fail the test, not hang it.
        while !writer.is_finished() {
            recorder.drain(&mut tally);
            std::thread::yield_now();
        }
    });
    recorder.drain(&mut tally);
    assert_eq!(tally.frames + tally.missed, FRAMES);
    // Every value is different: a torn or repeated slot would show as a second frame in one.
    assert!(tally.draws.values().all(|&frames| frames == 1));
}
