//! No line of the bridge feeds an amplifier that has no supply.
//!
//! The amplifier task of the firmware, run millisecond by millisecond against a board whose
//! supply, host and I2S feeder come and go. The lines are looked at every millisecond.

use melosik_bridge_core::amp::{Amp, Line, Lines, Op, PROBE, SETTLE_MS, Seq};
use melosik_bridge_core::control::{
    self, Action, DETECT_MS, Outcome, Step, Supervisor, Wanted, judge,
};
use melosik_bridge_core::indicator::AmpState;
use melosik_bridge_core::volume::DB;

const RATE: u32 = 48_000;
const VOLUME: i16 = -20 * DB;

// As in the firmware: poll of the error line, wait for the feeder.
const POLL_MS: u64 = 10;
const APPLY_WAIT_MS: u64 = 20;
/// A transfer nobody answers, at worst: two attempts at their time limit, and a bus recovery.
const DEAD_TRANSFER_MS: u64 = 42;
const DEAD_PROBE_MS: u64 = PROBE.len() as u64 * DEAD_TRANSFER_MS;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Wiring {
    /// The bridge board: the four lines reach an MA12070P.
    Board,
    /// Jumper wires: an MA12070P always enabled, no line reaches it.
    Jumpers,
    /// A TAS5756M, which has none of the lines.
    Amp4,
}

const WIRINGS: [Wiring; 3] = [Wiring::Board, Wiring::Jumpers, Wiring::Amp4];

/// A value that changes at given times.
#[derive(Clone, Debug)]
struct Track<T>(Vec<(u64, T)>);

impl<T: Copy> Track<T> {
    fn at(&self, t: u64) -> T {
        self.0.iter().rev().find(|c| c.0 <= t).unwrap().1
    }
}

/// On from `from` to `to`.
fn between(from: u64, to: u64) -> Track<bool> {
    Track(vec![(0, false), (from, true), (to, false)])
}

/// `on` for `on_ms`, then `off` for `off_ms`, again and again up to `end`.
fn flapping<T: Copy>(on: T, on_ms: u64, off: T, off_ms: u64, end: u64) -> Track<T> {
    let period = on_ms + off_ms;
    let changes = (0..end).step_by(period as usize);
    Track(changes.flat_map(|t| [(t, on), (t + on_ms, off)]).collect())
}

fn always<T>(v: T) -> Track<T> {
    Track(vec![(0, v)])
}

const NEVER: u64 = u64::MAX;

#[derive(Clone, Debug)]
struct Scene {
    wiring: Wiring,
    supply: Track<bool>,
    host: Track<bool>,
    rate: Track<u32>,
    /// The feeder does not take the rate changes.
    stuck: Track<bool>,
    /// The amplifier reports an error, on its line when it is enabled and in its register.
    error: Track<bool>,
    /// The I2C bus reaches the amplifier.
    i2c: Track<bool>,
    /// A level of the error line that the amplifier has no part in: a bad contact, or noise on
    /// an input that nothing drives.
    line: Track<Option<bool>>,
}

impl Scene {
    fn new(wiring: Wiring) -> Scene {
        Scene {
            wiring,
            supply: always(true),
            host: always(true),
            rate: always(RATE),
            stuck: always(false),
            error: always(false),
            i2c: always(true),
            line: always(None),
        }
    }
}

/// The error line cut the action under way.
struct LineCut;

struct Bench {
    scene: Scene,
    sup: Supervisor,
    action: Action,
    now: u64,
    lines: Lines,
    regs: Vec<(u8, u8)>,
    found: bool,
    applied_rate: u32,
    error_low: bool,
    fell: bool,
    /// For how long each line has been high without a supply behind it: booster, enable,
    /// mute, clocks.
    fed: [u64; 4],
    worst_fed: [u64; 4],
    /// Every change of the clocks.
    clocks: Vec<(u64, bool)>,
    cuts: Vec<u64>,
    detections: u32,
}

impl Bench {
    fn new(scene: Scene) -> Bench {
        Bench {
            scene,
            sup: Supervisor::new(RATE),
            action: Action::Wait(0),
            now: 0,
            lines: Lines::SAFE,
            regs: Vec::new(),
            found: false,
            applied_rate: RATE,
            error_low: true,
            fell: false,
            fed: [0; 4],
            worst_fed: [0; 4],
            clocks: Vec::new(),
            cuts: Vec::new(),
            detections: 0,
        }
    }

    fn amp(&self) -> Amp {
        match self.scene.wiring {
            Wiring::Board | Wiring::Jumpers => Amp::Ma12070p,
            Wiring::Amp4 => Amp::Tas5756m,
        }
    }

    fn supplied(&self) -> bool {
        self.scene.supply.at(self.now)
    }

    fn enabled(&self) -> bool {
        self.scene.wiring != Wiring::Board || self.lines.enable
    }

    fn line_low(&self) -> bool {
        if let Some(high) = self.scene.line.at(self.now) {
            return !high;
        }
        self.scene.wiring != Wiring::Board
            || !self.supplied()
            || (self.lines.enable && self.scene.error.at(self.now))
    }

    fn set(&mut self, line: Line, on: bool) {
        let before = self.lines;
        self.lines.set(line, on);
        let l = self.lines;
        assert!(
            l.clocks || !l.enable,
            "{}: enabled without clocks",
            self.now
        );
        if l.clocks != before.clocks {
            self.clocks.push((self.now, l.clocks));
            assert!(l.mute && !l.enable, "{}: it would click", self.now);
        }
        if !self.enabled() {
            self.regs.clear();
        }
    }

    fn safe(&mut self) {
        self.set(Line::Mute, true);
        self.set(Line::Enable, false);
        self.set(Line::Clocks, false);
    }

    /// One millisecond goes by. Returns true when the task is to be woken up.
    fn tick(&mut self) -> Result<bool, LineCut> {
        let high = [
            self.lines.booster,
            self.lines.enable,
            !self.lines.mute,
            self.lines.clocks,
        ];
        let supplied = self.supplied();
        for (i, high) in high.into_iter().enumerate() {
            self.fed[i] = if high && !supplied {
                self.fed[i] + 1
            } else {
                0
            };
            self.worst_fed[i] = self.worst_fed[i].max(self.fed[i]);
        }
        let host = self.scene.host.at(self.now);
        self.now += 1;
        if !self.supplied() {
            self.regs.clear();
        }
        let mut wake = host != self.scene.host.at(self.now);
        if self.now.is_multiple_of(POLL_MS) {
            let low = self.line_low();
            let fall = low && !self.error_low;
            self.error_low = low;
            if fall {
                if self.sup.cuts(self.action, self.now) {
                    return Err(LineCut);
                }
                self.fell = true;
                wake = true;
            }
        }
        Ok(wake)
    }

    fn pass_time(&mut self, ms: u64) -> Result<(), LineCut> {
        for _ in 0..ms {
            self.tick()?;
        }
        Ok(())
    }

    /// Whether an amplifier acknowledges a transfer.
    fn transfer(&mut self) -> Result<bool, LineCut> {
        let answers = self.supplied() && self.enabled() && self.scene.i2c.at(self.now);
        self.pass_time(if answers { 1 } else { DEAD_TRANSFER_MS })?;
        Ok(answers)
    }

    fn probe(&mut self) -> Result<Outcome, LineCut> {
        self.found = false;
        for (amp, _) in PROBE {
            let own = self.amp() == amp;
            let answers = self.transfer()?;
            if own && answers {
                self.found = true;
                return Ok(Outcome::Done);
            }
        }
        Ok(Outcome::Failed)
    }

    fn write(&mut self, seq: &Seq) -> Result<Outcome, LineCut> {
        for op in seq.as_slice() {
            match *op {
                Op::Set(line, on) => self.set(line, on),
                Op::DelayMs(ms) => self.pass_time(ms.into())?,
                Op::Write(r, v) => {
                    if !self.transfer()? {
                        return Ok(Outcome::Failed);
                    }
                    self.regs.retain(|x| x.0 != r);
                    self.regs.push((r, v));
                }
            }
        }
        Ok(Outcome::Done)
    }

    fn check(&mut self, volume: i16, mute: bool) -> Result<Outcome, LineCut> {
        let amp = self.amp();
        if amp.error_register().is_some() && !self.transfer()? {
            return Ok(Outcome::Failed);
        }
        let error = self.scene.error.at(self.now);
        let error = amp.error_register().map(|_| if error { 0x02 } else { 0 });
        let mut mismatch = false;
        for want in amp.expected(volume, mute).as_slice() {
            if !self.transfer()? {
                return Ok(Outcome::Failed);
            }
            mismatch |= !self.regs.contains(want);
        }
        Ok(judge(error, mismatch))
    }

    fn retime(&mut self, rate: u32) -> Result<Outcome, LineCut> {
        let mut outcome = Outcome::Done;
        for step in control::handshake(self.found && self.sup.powered()) {
            match step {
                Step::Mute => {
                    let seq = self.amp().registers(VOLUME, true);
                    if self.write(&seq)? == Outcome::Failed {
                        self.safe();
                        outcome = Outcome::Failed;
                    }
                }
                Step::HoldMute => self.set(Line::Mute, true),
                Step::WaitMs(ms) => self.pass_time(ms.into())?,
                Step::AwaitApplied => {
                    if self.scene.stuck.at(self.now) {
                        self.pass_time(APPLY_WAIT_MS)?;
                        return Ok(control::not_applied(outcome));
                    }
                    self.applied_rate = rate;
                }
                Step::Flush | Step::Publish | Step::Seed => {}
            }
        }
        Ok(outcome)
    }

    fn run(&mut self, action: Action) -> Result<Outcome, LineCut> {
        match action {
            Action::Wait(ms) => {
                for _ in 0..ms {
                    if self.tick()? {
                        break;
                    }
                }
            }
            Action::Start { .. } | Action::Stop { .. } => match action.op() {
                Some(Op::Set(line, on)) => self.set(line, on),
                Some(Op::DelayMs(ms)) => self.pass_time(ms.into())?,
                _ => panic!("{action:?}"),
            },
            Action::Detect => {
                assert_eq!(self.lines, Lines::SAFE, "{}: raised to look", self.now);
                self.detections += 1;
                return self.probe();
            }
            Action::Probe => return self.probe(),
            Action::Retime { rate } => return self.retime(rate),
            Action::Cut => return Err(LineCut),
            Action::PowerUp { volume } => return self.write(&self.amp().power_up(volume)),
            Action::PowerDown => return self.write(&self.amp().power_down()),
            Action::Output { volume, mute } => {
                return self.write(&self.amp().output(volume, mute));
            }
            Action::Check { volume, mute } | Action::LineCheck { volume, mute } => {
                return self.check(volume, mute);
            }
            Action::Restart => panic!("no restart asked"),
        }
        Ok(Outcome::Done)
    }

    /// Runs the task up to `end`, and to the end of the action under way then.
    fn run_to(&mut self, end: u64) {
        let mut idle = 0;
        while self.now < end {
            let started = self.now;
            let wanted = Wanted {
                bus: self.scene.host.at(self.now),
                playing: self.applied_rate == self.scene.rate.at(self.now),
                volume: VOLUME,
                mute: false,
                rate: self.scene.rate.at(self.now),
                error_low: self.error_low,
                restart: false,
            };
            let action = self.sup.next(&wanted, self.now);
            self.action = action;
            let outcome = self.run(action).unwrap_or_else(|LineCut| {
                self.cuts.push(self.now);
                Outcome::ErrorLine
            });
            if self.sup.report(action, outcome, self.now) {
                self.safe();
            }
            if std::mem::take(&mut self.fell) {
                self.sup.error_fell();
            }
            assert!(self.now - started < 900, "{action:?} starves the watchdog");
            idle = if self.now == started { idle + 1 } else { 0 };
            assert!(idle < 20, "{}: {action:?} loops", self.now);
        }
    }

    fn plays(&self) -> bool {
        let expected = self.amp().expected(VOLUME, false);
        self.sup.powered()
            && self.lines.clocks
            && !self.lines.mute == (self.amp() == Amp::Ma12070p)
            && expected.as_slice().iter().all(|e| self.regs.contains(e))
    }

    /// The time the amplifier starts to play.
    fn run_to_play(&mut self, limit: u64) -> u64 {
        while !self.plays() {
            assert!(self.now < limit, "still silent: {:?}", self.scene);
            self.run_to(self.now + 1);
        }
        self.now
    }

    /// Nothing is left high.
    fn assert_dark(&self) {
        assert_eq!(self.lines, Lines::SAFE, "{:?}", self.scene);
    }

    fn worst_clocks(&self) -> u64 {
        self.worst_fed[3]
    }
}

/// From a supply seen to the sound: `START`, then the first transfers.
const START_MS: u64 = 300;
const FIRST_TRANSFERS_MS: u64 = 60;

/// Longest detection of a supply that has just come. A detection under way goes to its end;
/// without the error line it may have passed the address already, and the next one finds it.
fn detection_ms(wiring: Wiring) -> u64 {
    match wiring {
        Wiring::Board => DEAD_PROBE_MS + POLL_MS,
        Wiring::Jumpers | Wiring::Amp4 => DEAD_PROBE_MS + DETECT_MS + DEAD_TRANSFER_MS,
    }
}

/// Longest time the clocks run after the supply went, whatever the bridge was doing. With
/// the error line, a start that is lost goes to its probe. Without it, three checks in a row
/// must fail, a rate change may sit between two of them.
fn clocks_bound(wiring: Wiring) -> u64 {
    match wiring {
        Wiring::Board => START_MS + DEAD_PROBE_MS + 30,
        Wiring::Jumpers | Wiring::Amp4 => {
            3 * (control::CHECK_MS + DEAD_TRANSFER_MS) + 2 * DEAD_TRANSFER_MS
        }
    }
}

#[test]
fn every_supply_order_plays_and_feeds_no_dead_amplifier() {
    let hosts = [0, 7, 199, 203, 640, 1_000];
    for wiring in WIRINGS {
        for amp in (0..1_300).step_by(23) {
            for host in hosts {
                let mut b = Bench::new(Scene {
                    supply: between(amp, NEVER),
                    host: between(host, NEVER),
                    ..Scene::new(wiring)
                });
                let ready = amp.max(host).max(200);
                let limit = ready + detection_ms(wiring) + START_MS + FIRST_TRANSFERS_MS;
                b.run_to_play(limit);
                // Not one millisecond, not even to look for it.
                assert_eq!(b.worst_fed, [0; 4], "{:?}", b.scene);
                assert_eq!(b.clocks.len(), 1, "{:?}", b.scene);
                let seen = amp.max(1).next_multiple_of(POLL_MS);
                let line_first = wiring == Wiring::Board && seen <= host.max(200);
                assert_eq!(b.detections == 0, line_first, "{:?}", b.scene);
                b.run_to(if host == 0 {
                    u64::from(SETTLE_MS) + 3_000
                } else {
                    b.now + 2_000
                });
                assert!(b.plays(), "{:?}", b.scene);
                assert_eq!(b.clocks.len(), 1, "{:?}", b.scene);
                assert_eq!(b.cuts, []);
                assert_eq!(b.sup.state(), AmpState::Ok);
                assert_eq!(b.sup.line_unused(), wiring != Wiring::Board);
            }
        }
    }
}

#[test]
fn an_amplifier_never_supplied_gets_nothing() {
    for wiring in WIRINGS {
        let mut b = Bench::new(Scene {
            supply: always(false),
            rate: Track(vec![(0, RATE), (5_000, 44_100)]),
            stuck: between(5_000, 6_000),
            ..Scene::new(wiring)
        });
        b.run_to(60_000);
        assert_eq!(b.worst_fed, [0; 4]);
        assert_eq!(b.clocks, []);
        assert_eq!(b.sup.state(), AmpState::Missing);
        assert_eq!(b.applied_rate, 44_100, "the stream follows the host");
        // Its pace holds, whatever the time without an amplifier.
        assert!(b.detections > 60, "{}", b.detections);
    }
}

#[test]
fn nothing_is_raised_without_a_host() {
    for wiring in WIRINGS {
        for supply in [always(true), always(false), between(2_000, 4_000)] {
            let mut b = Bench::new(Scene {
                supply,
                host: always(false),
                ..Scene::new(wiring)
            });
            b.run_to(10_000);
            assert_eq!(b.clocks, []);
            assert_eq!(b.detections, 0);
            b.assert_dark();
            assert_eq!(b.sup.state(), AmpState::Off);
        }
    }
}

/// What the bridge does when the supply goes; the times cover the start, the play, then the
/// change and what follows it.
fn stories(wiring: Wiring) -> [Scene; 6] {
    let base = Scene::new(wiring);
    let change = Track(vec![(0, RATE), (1_500, 44_100)]);
    [
        base.clone(),
        Scene {
            rate: change.clone(),
            ..base.clone()
        },
        Scene {
            rate: change.clone(),
            stuck: between(1_500, NEVER),
            ..base.clone()
        },
        Scene {
            host: between(0, 1_500),
            ..base.clone()
        },
        Scene {
            host: between(0, 1_500),
            rate: change,
            stuck: between(1_500, NEVER),
            ..base.clone()
        },
        Scene {
            rate: Track(vec![(0, RATE), (1, 44_100)]),
            stuck: between(1, NEVER),
            ..base
        },
    ]
}

/// What a rate change refused from the start on adds: it is tried again after each step that
/// runs with the clocks, six of `START` and four of `STOP`.
const REFUSED_START_MS: u64 = 10 * APPLY_WAIT_MS;

#[test]
fn a_supply_lost_at_any_time_stops_every_line() {
    for wiring in WIRINGS {
        for story in stories(wiring) {
            let mut bound = clocks_bound(wiring);
            // The booster falls last, 200 ms after the others. A rate change the feeder
            // refuses, tried again between the checks, puts it off.
            let mut booster = bound + 200;
            if story.stuck.0.len() > 1 {
                booster += 3 * (DEAD_TRANSFER_MS + 30 + APPLY_WAIT_MS);
            }
            if story.stuck.at(1) {
                bound += REFUSED_START_MS;
            }
            for lost in (0..2_600).step_by(7) {
                let mut b = Bench::new(Scene {
                    supply: between(0, lost),
                    ..story.clone()
                });
                b.run_to(lost + 6_000);
                assert!(b.worst_clocks() <= bound, "{:?} {:?}", b.worst_fed, b.scene);
                assert!(b.worst_fed[0] <= booster, "{:?} {:?}", b.worst_fed, b.scene);
                assert!(b.worst_fed[1] <= bound, "{:?}", b.scene);
                assert!(b.worst_fed[2] <= bound, "{:?}", b.scene);
                b.assert_dark();
                let state = if b.scene.host.at(b.now) {
                    AmpState::Missing
                } else {
                    AmpState::Off
                };
                assert_eq!(b.sup.state(), state, "{:?}", b.scene);
            }
        }
    }
}

#[test]
fn a_supply_back_after_any_absence_plays_again() {
    for wiring in WIRINGS {
        for lost in [120, 330, 480, 700, 1_490, 1_510, 1_530, 2_000, 20_005] {
            for absence in [1, 4, 11, 45, 240, 500, 1_100, 3_000, 9_000] {
                let mut b = Bench::new(Scene {
                    supply: Track(vec![(0, true), (lost, false), (lost + absence, true)]),
                    rate: Track(vec![(0, RATE), (1_500, 44_100)]),
                    ..Scene::new(wiring)
                });
                b.run_to(lost + absence + 12_000);
                assert!(b.plays(), "{:?}", b.scene);
                assert_eq!(b.sup.state(), AmpState::Ok);
                assert!(b.worst_clocks() <= clocks_bound(wiring), "{:?}", b.scene);
            }
        }
    }
}

/// Faults that come and go faster than the time without a cut that brings the shortest backoff
/// back.
fn flickers(wiring: Wiring, on: u64, off: u64, end: u64) -> [Scene; 5] {
    let base = Scene::new(wiring);
    [
        Scene {
            supply: flapping(true, on, false, off, end),
            ..base.clone()
        },
        Scene {
            i2c: flapping(true, on, false, off, end),
            ..base.clone()
        },
        Scene {
            error: flapping(false, on, true, off, end),
            ..base.clone()
        },
        Scene {
            line: flapping(None, on, Some(false), off, end),
            ..base.clone()
        },
        // The worst for the clocks: a line that announces a supply that is not there.
        Scene {
            supply: always(false),
            line: flapping(Some(true), on, None, off, end),
            ..base
        },
    ]
}

#[test]
fn a_fault_that_comes_and_goes_starts_the_amplifier_less_and_less() {
    for wiring in WIRINGS {
        let mut most = [0; 5];
        for on in [15, 90, 400, 650, 1_100, 4_000, 17_000] {
            for off in [12, 130, 700, 3_000] {
                let end = (5 * (on + off)).max(40_000);
                for (i, scene) in flickers(wiring, on, off, end).into_iter().enumerate() {
                    let mut b = Bench::new(scene);
                    b.run_to(end);
                    assert!(
                        b.worst_clocks() <= clocks_bound(wiring),
                        "{:?} {wiring:?} {i} {on} {off}",
                        b.worst_fed
                    );
                    let mut backoff = u64::from(control::BACKOFF_MIN_MS);
                    for run in b.clocks.windows(3).step_by(2) {
                        let (up, down, again) = (run[0].0, run[1].0, run[2].0);
                        // Gaps too short to drop the amplifier may let it play that long.
                        if down - up >= control::BACKOFF_RESET_MS {
                            backoff = u64::from(control::BACKOFF_MIN_MS);
                        }
                        // The backoff runs from the cut; a clean stop mutes for 30 ms before
                        // it stops the clocks.
                        let rest = again - down;
                        assert!(
                            rest + 30 >= backoff,
                            "{rest} < {backoff}: {wiring:?} {i} {on} {off}"
                        );
                        backoff = (backoff * 2).min(u64::from(control::BACKOFF_MAX_MS));
                    }
                    most[i] = most[i].max(b.clocks.len() / 2);
                }
            }
        }
        // Two faults go unseen: a line that is not wired, and an amplifier without an error
        // register.
        let seen = match wiring {
            Wiring::Board => [true; 5],
            Wiring::Jumpers => [true, true, true, false, true],
            Wiring::Amp4 => [true, true, false, false, true],
        };
        assert_eq!(most.map(|m| m > 3), seen, "{wiring:?}: {most:?}");
    }
}

#[test]
fn noise_on_an_unwired_error_line_cuts_nothing() {
    for wiring in [Wiring::Jumpers, Wiring::Amp4] {
        for high in [11, 20] {
            for gap in [35, 101, 690] {
                let settled = u64::from(SETTLE_MS) + 2_000;
                let mut noise = flapping(Some(true), high, None, gap, 40_000).0;
                noise.retain(|c| c.0 > settled);
                noise.insert(0, (0, None));
                let mut b = Bench::new(Scene {
                    line: Track(noise),
                    ..Scene::new(wiring)
                });
                b.run_to(40_000);
                assert!(b.plays(), "{:?} {high} {gap}", b.scene.wiring);
                assert_eq!(b.cuts, []);
                assert_eq!(b.clocks.len(), 1);
                assert!(b.sup.line_unused());
            }
        }
    }
}

#[test]
fn a_silent_amplifier_is_dropped_at_once_by_a_refused_rate_change() {
    for wiring in WIRINGS {
        for silent in 2_000..2_100 {
            let mut b = Bench::new(Scene {
                rate: Track(vec![(0, RATE), (1_500, 44_100)]),
                stuck: between(1_500, 5_000),
                i2c: between(0, silent),
                ..Scene::new(wiring)
            });
            b.run_to(silent - 100);
            assert!(b.sup.powered());
            let bound = silent + 2 * (DEAD_TRANSFER_MS + 30 + APPLY_WAIT_MS);
            while b.sup.powered() {
                b.run_to(b.now + 1);
                assert!(b.now <= bound, "{wiring:?} {silent}");
            }
            assert_eq!(b.sup.state(), AmpState::Missing);
            b.run_to(8_000);
            assert_eq!(b.applied_rate, 44_100, "the change is not forgotten");
        }
    }
}

#[test]
fn the_error_line_stops_the_clocks_within_its_poll() {
    // Past the settling window, where the line cuts by itself.
    let settled = u64::from(SETTLE_MS) + 2_000;
    for lost in settled..settled + 2 * POLL_MS {
        let mut b = Bench::new(Scene {
            supply: between(0, lost),
            ..Scene::new(Wiring::Board)
        });
        b.run_to(lost + 2_000);
        assert_eq!(b.cuts.len(), 1);
        assert!(b.cuts[0] - lost <= POLL_MS);
        assert_eq!(b.clocks[1], (b.cuts[0], false));
        assert!(b.worst_clocks() <= POLL_MS, "{:?}", b.worst_fed);
        assert!(b.worst_fed[0] <= POLL_MS + 200, "{:?}", b.worst_fed);
        assert_eq!(b.sup.state(), AmpState::Missing);
    }
}

#[test]
fn the_error_line_stops_the_clocks_soon_within_the_settling_window() {
    for lost in 1_000..1_000 + 2 * POLL_MS {
        let mut b = Bench::new(Scene {
            supply: between(0, lost),
            ..Scene::new(Wiring::Board)
        });
        b.run_to(lost + 2_000);
        // The registers are asked, and one transfer without an answer is enough.
        let bound = POLL_MS + 2 * DEAD_TRANSFER_MS;
        assert!(b.worst_clocks() <= bound, "{:?}", b.worst_fed);
    }
}

#[test]
fn an_error_of_a_supplied_amplifier_is_a_fault() {
    let at = u64::from(SETTLE_MS) + 2_003;
    for (wiring, error) in [
        (Wiring::Board, at),
        (Wiring::Board, 3_003),
        (Wiring::Jumpers, at),
    ] {
        let mut b = Bench::new(Scene {
            error: between(error, error + 20_000),
            ..Scene::new(wiring)
        });
        // The check that finds the error starts before it at worst.
        b.run_to(error - control::CHECK_MS);
        assert!(b.plays());
        let played = b.clocks.len();
        b.run_to(error + 1_000);
        assert_eq!(b.sup.state(), AmpState::Fault, "{wiring:?}");
        assert!(!b.clocks[played].1, "cut with the amplifier");
        let delay = b.clocks[played].0 - error;
        let bound = if wiring == Wiring::Board {
            POLL_MS + 2
        } else {
            control::CHECK_MS + POLL_MS
        };
        assert!(delay <= bound, "{wiring:?}: {delay} ms");
        while b.now < error + 20_000 {
            b.run_to(b.now + 1);
            assert_ne!(b.sup.state(), AmpState::Missing, "it has its supply");
        }
        assert!(b.clocks.len() < 16, "tried again with a growing delay");
        b.run_to_play(error + 32_000);
        assert_eq!(b.worst_fed, [0; 4]);
    }
}

#[test]
fn a_host_that_leaves_stops_the_clocks_of_a_disabled_amplifier() {
    for wiring in WIRINGS {
        let mut b = Bench::new(Scene {
            host: Track(vec![(0, true), (2_000, false), (4_000, true)]),
            ..Scene::new(wiring)
        });
        b.run_to(3_999);
        b.assert_dark();
        assert_eq!(b.clocks.len(), 2);
        assert!(b.clocks[1].0 - 2_000 <= 100, "{:?}", b.clocks);
        // `set` has checked that each change found the amplifier muted and disabled.
        b.run_to_play(4_000 + detection_ms(wiring) + START_MS + FIRST_TRANSFERS_MS);
        assert_eq!(b.clocks.len(), 3);
    }
}
