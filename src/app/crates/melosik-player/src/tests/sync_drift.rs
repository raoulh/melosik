//! An output whose crystal runs fast or slow against the clock, played tick by tick for
//! minutes. Each frame of the stream carries its own number (low half left, high half right),
//! so the frame heard is read off the output, apart from what the engine counts.

use std::collections::VecDeque;
use std::io::Write;
use std::sync::Arc;
use std::time::Duration;

use melosik_core::{Clock, PlayerEvent};
use melosik_slimproto::{ClientMessage, ServerMessage, Strm, StrmCommand};
use melosik_testkit::FakeClock;

use super::sync::{RATE, clocked, session_on};
use super::{Rig, raw_le, start};
use crate::{Action, Session, Step, StreamProducer};

pub(super) const TICK: Duration = Duration::from_millis(1);
/// LMS's `_CheckSync` period.
pub(super) const CHECK: Duration = Duration::from_millis(950);
/// What a STAT may differ from the frame heard by, on top of the drift since the engine last
/// wrote: ms rounding on both sides, and the 1 ms tick.
pub(super) const SLACK: i64 = 2;
/// The lowest deviation LMS corrects.
const THRESHOLD: i64 = 10;
/// Long enough for a correction to be heard behind the output delay before the next check.
const HOLD: Duration = Duration::from_millis(1_900);
const MINUTES: Duration = Duration::from_secs(180);

pub(super) fn ms(frames: u64) -> i64 {
    i64::try_from(frames * 1000 / RATE).unwrap()
}

pub(super) fn signed(d: Duration) -> i64 {
    i64::try_from(d.as_millis()).unwrap()
}

/// Frames the output has played after `t` if it is `ppm` parts per million fast.
pub(super) fn output_frames(t: Duration, ppm: i64) -> u64 {
    let rate = i128::from(RATE) * (1_000_000 + i128::from(ppm));
    u64::try_from(t.as_micros().cast_signed() * rate / 1_000_000_000_000).unwrap()
}

pub(super) struct Member {
    pub(super) r: Rig,
    pub(super) clock: Arc<FakeClock>,
    pub(super) session: Session,
    pub(super) stream: StreamProducer,
    pub(super) ppm: i64,
    /// Frames the output keeps queued, as a device whose write blocks once its buffer is full.
    pub(super) fill: u64,
    pub(super) t: Duration,
    /// When the engine last wrote to the output, and so last read its delay.
    pub(super) updated: Duration,
    /// Drift run on blind before the last write that a STAT may already have sent: it cannot
    /// be taken back, only held until the audio catches up.
    pub(super) held: i64,
    /// Frames skipped in what was heard since the last write, and when audio was first heard
    /// past a skip or a silence: the engine sees the mark at the next write only, and holds
    /// elapsed until then.
    pub(super) jumped: u64,
    pub(super) resumed: Option<Duration>,
    /// Whether the last frame heard was silence.
    pub(super) silent: bool,
    pub(super) fed: u32,
    pub(super) played: u64,
    /// Frame numbers written and not heard yet; 0 is silence.
    pub(super) queued: VecDeque<u32>,
    pub(super) heard: u32,
    pub(super) in_output: u32,
    pub(super) last_stat: i64,
    /// The engine is not stepped, as when the thread that owns the output stalls.
    pub(super) stalled: bool,
    /// Frames of silence and of the stream written to the output so far.
    pub(super) zeros: u64,
    pub(super) real: u64,
    /// The output reports its position in whole periods of this many frames.
    pub(super) quantum: u64,
}

impl Member {
    pub(super) fn new(ppm: i64, fill: u64) -> Self {
        let (mut r, clock) = clocked(0);
        r.out.with(|o| o.heard = Some(0));
        let stream = r.stream(start(raw_le(), true), &[], true).unwrap();
        let session = session_on(r.status.clone(), clock.monotonic());
        let mut m = Self {
            r,
            clock,
            session,
            stream,
            ppm,
            fill,
            t: Duration::ZERO,
            updated: Duration::ZERO,
            held: 0,
            jumped: 0,
            resumed: None,
            silent: false,
            fed: 0,
            played: 0,
            queued: VecDeque::new(),
            heard: 0,
            in_output: 0,
            last_stat: 0,
            stalled: false,
            zeros: 0,
            real: 0,
            quantum: 1,
        };
        m.top_up();
        m
    }

    pub(super) fn feed(&mut self) {
        let n = (self.stream.slots() / 4).min(4096);
        let bytes: Vec<u8> = (self.fed + 1..=self.fed + n as u32)
            .flat_map(|k| {
                let [a, b, c, d] = k.to_le_bytes();
                [a, b, c, d]
            })
            .collect();
        self.stream.write_all(&bytes).unwrap();
        self.fed += n as u32;
    }

    pub(super) fn pull(&mut self) {
        let samples = self.r.out.with(|o| std::mem::take(&mut o.samples));
        for f in samples.as_chunks::<2>().0 {
            let half = |s: i32| u32::from((s >> 16) as u16);
            let k = half(f[0]) | half(f[1]) << 16;
            self.in_output = self.in_output.max(k);
            self.queued.push_back(k);
            if k == 0 {
                self.zeros += 1;
            } else {
                self.real += 1;
            }
        }
    }

    pub(super) fn written(&self) -> u64 {
        self.r.out.with(|o| o.written)
    }

    /// Steps the engine as long as the output has room, as its blocking write would.
    pub(super) fn top_up(&mut self) {
        for _ in 0..10_000 {
            if self.written() - self.played >= self.fill {
                return;
            }
            self.feed();
            let before = self.written();
            let step = self.r.engine.step();
            if self.written() != before {
                self.held = self.ahead(self.t);
                self.jumped = 0;
                self.resumed = None;
                self.updated = self.t;
            }
            self.pull();
            if matches!(step, Step::Idle(_)) {
                return;
            }
        }
        panic!("the engine never filled the output");
    }

    pub(super) fn tick(&mut self) {
        let due = output_frames(self.t + TICK, self.ppm) - output_frames(self.t, self.ppm);
        self.clock.advance(TICK);
        self.t += TICK;
        // An output with nothing left to play stops, as a device does on an underrun.
        let n = due.min(self.written() - self.played);
        for _ in 0..n {
            let k = self.queued.pop_front().unwrap();
            if k != 0 {
                if self.heard != 0 && (self.silent || k != self.heard + 1) {
                    let gap = k.checked_sub(self.heard + 1);
                    let gap = gap.unwrap_or_else(|| panic!("frame {k} heard after {}", self.heard));
                    self.resumed.get_or_insert(self.t);
                    self.jumped += u64::from(gap);
                }
                self.heard = k;
            }
            self.silent = k == 0;
        }
        self.played += n;
        let q = self.quantum;
        self.r.out.with(|o| o.heard = Some(self.played / q * q));
        if !self.stalled {
            self.top_up();
        }
        for ev in self.r.events.try_iter() {
            assert_ne!(ev, PlayerEvent::StreamStarved, "at {:?}", self.t);
        }
    }

    pub(super) fn check(&mut self, what: &str, elapsed: u32) -> i64 {
        let e = i64::from(elapsed);
        let at = self.t;
        assert!(e >= self.last_stat, "{what} went back at {at:?}");
        assert!(
            e <= ms(u64::from(self.in_output)),
            "{what} past the audio in the output at {at:?}"
        );
        let heard = ms(u64::from(self.heard));
        let mut late = ms(self.quantum);
        if let Some(resumed) = self.resumed {
            late += ms(self.jumped) + signed(at - resumed);
        }
        assert!(
            e - heard <= SLACK + self.ahead(at) && heard - e <= late + SLACK + self.behind(at),
            "{what} {e} ms, heard {heard} ms at {at:?}"
        );
        self.last_stat = e;
        e
    }

    /// How far elapsed may run ahead of the frame heard at `t`: between two writes the player
    /// only has the nominal clock to run elapsed on with, which a slow output lags, and what it
    /// ran ahead is held after a write while the audio catches up.
    fn ahead(&self, t: Duration) -> i64 {
        let since = signed(t - self.updated);
        let caught = since * (1_000_000 - self.ppm.abs()) / 1_000_000;
        let drift = if self.ppm < 0 { self.drift(t) } else { 0 };
        drift + (self.held - caught).max(0)
    }

    /// How far elapsed may lag the frame heard at `t`: a fast output runs ahead of the clock.
    fn behind(&self, t: Duration) -> i64 {
        if self.ppm > 0 { self.drift(t) } else { 0 }
    }

    fn drift(&self, t: Duration) -> i64 {
        signed(t - self.updated) * self.ppm.abs() / 1_000_000
    }

    pub(super) fn handle(&mut self, actions: Vec<Action>) {
        for a in actions {
            match a {
                Action::Player(c) => self.r.cmd(c),
                Action::Send(ClientMessage::Stat(s)) => {
                    let what = String::from_utf8_lossy(&s.event).into_owned();
                    self.check(&what, s.elapsed_ms);
                }
                other => panic!("{other:?}"),
            }
        }
    }

    pub(super) fn strm(&mut self, cmd: StrmCommand, value: u32) {
        let now = self.clock.monotonic();
        let a = self
            .session
            .on_server(ServerMessage::Strm(Strm::command(cmd, value)), now);
        self.handle(a);
    }

    pub(super) fn stat(&mut self) -> i64 {
        let now = self.clock.monotonic();
        let a = self.session.on_server(
            ServerMessage::Strm(Strm::command(StrmCommand::Status, 0)),
            now,
        );
        let [Action::Send(ClientMessage::Stat(s))] = a.as_slice() else {
            panic!("{a:?}")
        };
        self.check("STAT", s.elapsed_ms)
    }

    /// Plays for `d`, a STAT read at each LMS check and handed to `each` with the time.
    pub(super) fn run(&mut self, d: Duration, mut each: impl FnMut(&mut Self, i64)) {
        let end = self.t + d;
        let mut next = self.t + CHECK;
        while self.t < end {
            self.tick();
            if self.t >= next {
                next += CHECK;
                let e = self.stat();
                each(self, e);
            }
        }
    }
}

/// Elapsed against the time played, on the nominal clock: what drift added or took.
pub(super) fn drift(m: &mut Member, since: Duration) -> i64 {
    m.stat() - signed(m.t - since)
}

pub(super) fn assert_drift(m: &mut Member, playing: Duration) {
    let want = signed(playing) * m.ppm / 1_000_000;
    let got = drift(m, Duration::ZERO);
    assert!(
        (got - want).abs() <= SLACK,
        "{} ppm: {got} ms, not {want}",
        m.ppm
    );
}

#[test]
fn elapsed_follows_an_output_running_fast_or_slow() {
    for ppm in [10_000, -10_000, 1_000, -1_000] {
        let mut m = Member::new(ppm, 4_410);
        m.run(MINUTES, |_, _| {});
        assert_drift(&mut m, MINUTES);
    }
}

#[test]
fn elapsed_follows_a_drifting_output_whose_delay_varies() {
    for ppm in [10_000, -10_000] {
        let mut m = Member::new(ppm, 4_410);
        let fills = [22_050, 441, 8_820, 2_048, 44_100, 1_024];
        let mut i = 0;
        m.run(MINUTES, |m, _| {
            i += 1;
            m.fill = fills[i / 4 % fills.len()];
        });
        assert_drift(&mut m, MINUTES);
    }
}

/// Corrects `m` as LMS does against a member on the nominal clock: a timed pause when ahead, a
/// skip when behind. Returns the corrections, positive for a pause.
fn lms_corrects(m: &mut Member) -> Vec<i64> {
    let ppm = m.ppm;
    let mut asked = Vec::new();
    let mut hold = Duration::ZERO;
    let mut sent: Option<Duration> = None;
    m.run(MINUTES, |m, e| {
        let dev = e - signed(m.t);
        if m.t < hold {
            return;
        }
        if let Some(at) = sent.take() {
            // Heard once and whole: all that is left is the drift since it was asked.
            let since = signed(m.t - at) * ppm / 1_000_000;
            assert!(
                (dev - since).abs() <= SLACK,
                "{dev} ms after a correction, {since} ms drift since"
            );
        }
        if dev.abs() >= THRESHOLD {
            let n = u32::try_from(dev.unsigned_abs()).unwrap();
            let cmd = if dev > 0 {
                StrmCommand::Pause
            } else {
                StrmCommand::Skip
            };
            m.strm(cmd, n);
            asked.push(dev);
            sent = Some(m.t);
            hold = m.t + HOLD;
        }
    });
    asked
}

#[test]
fn lms_pauses_a_member_ahead_once_per_correction() {
    let mut m = Member::new(10_000, 4_410);
    let asked = lms_corrects(&mut m);
    assert!(asked.len() > 50, "{asked:?}");
    assert!(asked.iter().all(|&d| d > 0), "{asked:?}");
    let total: i64 = asked.iter().sum();
    let left = drift(&mut m, Duration::ZERO) - signed(MINUTES) / 100 + total;
    assert!(left.abs() <= SLACK, "{left} ms not accounted for");
}

#[test]
fn lms_skips_a_member_behind_once_per_correction() {
    let mut m = Member::new(-10_000, 4_410);
    let asked = lms_corrects(&mut m);
    assert!(asked.len() > 50, "{asked:?}");
    assert!(asked.iter().all(|&d| d < 0), "{asked:?}");
    let total: i64 = asked.iter().sum();
    let left = drift(&mut m, Duration::ZERO) + signed(MINUTES) / 100 + total;
    assert!(left.abs() <= SLACK, "{left} ms not accounted for");
}

#[test]
fn elapsed_follows_a_drifting_output_across_a_pause_and_a_timed_resume() {
    for ppm in [10_000, -10_000] {
        let mut m = Member::new(ppm, 4_410);
        let half = MINUTES / 2;
        m.run(half, |_, _| {});
        assert_drift(&mut m, half);
        m.strm(StrmCommand::Pause, 0);
        let mut held = None;
        m.run(Duration::from_secs(5), |m, e| {
            if m.written() == m.played {
                assert_eq!(*held.get_or_insert(e), e, "elapsed moved while paused");
            }
        });
        let held = held.expect("the output never drained");
        // LMS resumes a group with a timed unpause; the session's jiffies started at zero.
        let wait = 200;
        let jiffies = u32::try_from(m.t.as_millis()).unwrap() + wait;
        m.strm(StrmCommand::Unpause, jiffies);
        m.run(half, |_, _| {});
        // The wait is silence of the nominal length, played at the drifted rate.
        let want = signed(half) * (1_000_000 + ppm) / 1_000_000 - i64::from(wait);
        let got = m.stat() - held;
        assert!(
            (got - want).abs() <= SLACK,
            "{ppm} ppm: {got} ms, not {want}"
        );
    }
}

#[test]
fn elapsed_lags_by_at_most_one_period_when_the_output_reports_whole_periods() {
    for ppm in [10_000, -10_000] {
        let mut m = Member::new(ppm, 4_410);
        m.quantum = 1_024;
        m.run(Duration::from_secs(60), |_, _| {});
    }
}
