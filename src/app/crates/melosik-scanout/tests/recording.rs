//! Recording is a switch of the whole process: alone in its test binary.

use melosik_scanout::frames::{self, FrameTimer, Tally};

fn show() {
    let mut timer = FrameTimer::start();
    timer.drawn();
    timer.shown();
}

#[test]
fn frames_count_once_recording_is_on_and_they_are_shown() {
    show();
    let recorder = frames::enable();
    let mut tally = Tally::default();
    recorder.drain(&mut tally);
    assert_eq!(tally.take().frames, 0, "recorded while off");

    show();
    let mut failed = FrameTimer::start();
    failed.drawn();
    drop(failed);
    show();
    frames::enable().drain(&mut tally);
    let summary = tally.take();
    assert_eq!((summary.frames, summary.missed), (2, 0));
}
