//! A group pause and resume with audio still in the output, on an output that keeps time with
//! the clock: LMS takes each STAT's elapsed as the audio heard at its jiffies, so it must count
//! every frame heard once, to the millisecond, through the drain and the resume.

use std::time::Duration;

use melosik_slimproto::StrmCommand;

use super::sync_drift::{Member, ms};

/// Half a second queued in the output when the pause arrives.
const FILL: u64 = 22_050;

/// Frames of the stream heard so far: written, less those still queued.
fn heard_count(m: &Member) -> u64 {
    let queued = m.queued.iter().filter(|&&k| k != 0).count() as u64;
    m.real - queued
}

/// Ticks for `d`, a STAT at each tick: it never goes back and is the audio heard, to the ms
/// rounding of both sides. Frames carry their number, so a frame heard twice or never would
/// set the last one heard apart from the count heard. Audio heard past a silence is only seen
/// at the next write: until then `Member::check` bounds the lag.
fn exact(m: &mut Member, d: Duration) {
    let end = m.t + d;
    while m.t < end {
        m.tick();
        assert_eq!(u64::from(m.heard), heard_count(m), "at {:?}", m.t);
        let e = m.stat();
        let heard = ms(u64::from(m.heard));
        let late = if m.resumed.is_some() { i64::MAX } else { 1 };
        assert!(
            e - heard <= 1 && heard - e <= late,
            "{e} ms, heard {heard} ms at {:?}",
            m.t
        );
    }
}

#[test]
fn elapsed_counts_each_frame_heard_once_across_a_pause_and_resume() {
    for timed in [false, true] {
        let mut m = Member::new(0, FILL);
        exact(&mut m, Duration::from_secs(3));
        assert!(
            m.written() - m.played > FILL / 2,
            "the output is nearly empty"
        );

        m.strm(StrmCommand::Pause, 0);
        let paused = ms(u64::from(m.heard));
        assert!(
            (m.last_stat - paused).abs() <= 1,
            "STMp {} ms, heard {paused} ms",
            m.last_stat
        );

        exact(&mut m, Duration::from_secs(2));
        assert_eq!(m.written(), m.played, "the output never drained");
        assert_eq!(m.heard, m.in_output, "audio written and never heard");
        let held = m.stat();
        assert!(
            held - paused >= 400,
            "{held} ms held, paused at {paused} ms"
        );

        let jiffies = if timed {
            u32::try_from(m.t.as_millis()).unwrap() + 200
        } else {
            0
        };
        m.strm(StrmCommand::Unpause, jiffies);
        exact(&mut m, Duration::from_secs(3));
        assert!(m.stat() - held >= 2_700, "{timed}: elapsed did not resume");
    }
}

#[test]
fn a_write_whose_delay_cannot_be_read_keeps_elapsed_on_the_audio_heard() {
    let mut m = Member::new(0, FILL);
    exact(&mut m, Duration::from_secs(2));
    m.r.out.with(|o| o.delay_fails = true);
    exact(&mut m, Duration::from_millis(300));
    m.r.out.with(|o| o.delay_fails = false);
    exact(&mut m, Duration::from_secs(1));
}
