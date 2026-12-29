//! What the app really does, one INFO line per interval: frames shown, audio gaps, CPU and
//! memory. Contract: architecture.md, "Logs and metrics".

use std::sync::Arc;
use std::time::Duration;

use melosik_config::Log;
use melosik_linux::usage::{Usage, usage};
use melosik_player::EngineStatus;
use melosik_scanout::frames::{self, Recorder, Summary, Tally};
use tokio::task::JoinSet;
use tokio::time::{Instant, sleep_until};

use crate::milestones::{self, Milestones};

/// The recorder holds more than a minute of motion at 60 frames per second.
const DRAIN: Duration = Duration::from_secs(20);

/// Starts the measurements. Without this call the display code counts nothing.
pub fn spawn(
    tasks: &mut JoinSet<()>,
    log: &Log,
    status: Arc<EngineStatus>,
    milestones: Arc<Milestones>,
) {
    let recorder = frames::enable();
    let interval = Duration::from_secs(log.metrics_interval_s.into());
    tasks.spawn(async move { run(recorder, interval, &status, &milestones).await });
}

async fn run(
    recorder: &Recorder,
    interval: Duration,
    status: &EngineStatus,
    milestones: &Milestones,
) {
    let mut meter = Meter::new(Instant::now(), Reading::now(status));
    let mut due = Instant::now() + interval;
    loop {
        sleep_until(due.min(Instant::now() + DRAIN)).await;
        recorder.drain(&mut meter.tally);
        let now = Instant::now();
        if now >= due {
            meter.report(now, Reading::now(status));
            due = now + interval;
        }
        meter.started = milestones.reached(milestones::RUNNING);
    }
}

/// Totals since the start of the process.
#[derive(Clone, Copy, Default)]
struct Reading {
    usage: Usage,
    underruns: u32,
    starvations: u32,
}

impl Reading {
    fn now(status: &EngineStatus) -> Self {
        Self {
            usage: usage(),
            underruns: EngineStatus::get(&status.underruns),
            starvations: EngineStatus::get(&status.starvations),
        }
    }
}

struct Meter {
    at: Instant,
    last: Reading,
    tally: Tally,
    /// The app was running at the last look: a display that counts has counted one by the next.
    started: bool,
    display: Display,
}

#[derive(PartialEq)]
enum Display {
    Waited,
    Counts,
    CountsNothing,
}

impl Meter {
    fn new(at: Instant, last: Reading) -> Self {
        Self {
            at,
            last,
            tally: Tally::default(),
            started: false,
            display: Display::Waited,
        }
    }

    fn report(&mut self, now: Instant, reading: Reading) {
        let summary = self.tally.take();
        if summary.frames > 0 {
            self.display = Display::Counts;
        } else if self.started && self.display == Display::Waited {
            self.display = Display::CountsNothing;
            tracing::info!("metrics: frames are not measured on this display");
        }
        let frames = (self.display == Display::Counts).then_some(summary);
        let elapsed = now.duration_since(self.at);
        log(elapsed, frames, &self.last, &reading);
        (self.at, self.last) = (now, reading);
    }
}

/// A field without a value is left out of the line.
fn log(elapsed: Duration, frames: Option<Summary>, last: &Reading, reading: &Reading) {
    let usage = reading.usage;
    tracing::info!(
        interval_s = tenth(elapsed.as_secs_f64()),
        frames = frames.map(|f| f.frames),
        frames_missed = frames.map(|f| f.missed).filter(|&missed| missed > 0),
        moving = frames.map(|f| f.moving),
        runs = frames.map(|f| f.runs),
        fps = frames.and_then(|f| f.fps).map(tenth),
        fps_slowest = frames.and_then(|f| f.min_fps).map(tenth),
        draw_p95_ms = frames.and_then(|f| f.draw_p95_ms),
        draw_max_ms = frames.and_then(|f| f.draw_max_ms),
        wait_mean_ms = frames.and_then(|f| f.wait_mean_ms).map(tenth),
        underruns = reading.underruns.wrapping_sub(last.underruns),
        starvations = reading.starvations.wrapping_sub(last.starvations),
        cpu_percent = cpu_percent(elapsed, last.usage.cpu, usage.cpu),
        rss_kib = usage.rss_kib,
        rss_peak_kib = usage.rss_peak_kib,
        "metrics"
    );
}

/// Of one core: several busy cores go past 100.
fn cpu_percent(elapsed: Duration, last: Option<Duration>, cpu: Option<Duration>) -> Option<f64> {
    let used = cpu?.saturating_sub(last?);
    (!elapsed.is_zero()).then(|| tenth(used.as_secs_f64() * 100.0 / elapsed.as_secs_f64()))
}

fn tenth(value: f64) -> f64 {
    (value * 10.0).round() / 10.0
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::Ordering::Relaxed;

    use melosik_scanout::frames::Frame;

    use super::*;
    use crate::tests::logged;

    const S: Duration = Duration::from_secs(1);

    fn frame(start_ms: u64) -> Frame {
        Frame {
            start: Duration::from_millis(start_ms),
            draw: Duration::from_micros(12_340),
            wait: Duration::from_micros(4_560),
        }
    }

    fn reading(cpu_ms: u64, underruns: u32, starvations: u32) -> Reading {
        Reading {
            usage: Usage {
                cpu: Some(Duration::from_millis(cpu_ms)),
                rss_kib: Some(40_960),
                rss_peak_kib: Some(45_678),
            },
            underruns,
            starvations,
        }
    }

    /// The fields of each line, without its time and level.
    fn lines(log: &str) -> Vec<&str> {
        let texts = log.lines().filter_map(|l| l.split_once("metrics: "));
        texts.map(|(_, text)| text).collect()
    }

    #[test]
    fn a_line_gives_what_happened_since_the_previous_one() {
        let start = Instant::now();
        let mut meter = Meter::new(start, reading(1_000, 2, 5));
        let ((), log) = logged(|| {
            for i in 0..11 {
                meter.tally.add(frame(i * 20));
            }
            meter.report(start + 10 * S, reading(3_350, 3, 5));
            meter.report(start + 20 * S, reading(3_450, 3, 7));
        });
        assert_eq!(
            lines(&log),
            [
                "metrics interval_s=10.0 frames=11 moving=10 runs=1 fps=50.0 fps_slowest=50.0 \
                 draw_p95_ms=12.3 draw_max_ms=12.3 wait_mean_ms=4.6 underruns=1 starvations=0 \
                 cpu_percent=23.5 rss_kib=40960 rss_peak_kib=45678",
                "metrics interval_s=10.0 frames=0 moving=0 runs=0 underruns=0 starvations=2 \
                 cpu_percent=1.0 rss_kib=40960 rss_peak_kib=45678",
            ]
        );
    }

    #[test]
    fn a_display_that_counts_nothing_is_said_once() {
        let start = Instant::now();
        let mut meter = Meter::new(start, Reading::default());
        let ((), log) = logged(|| {
            meter.report(start + S, Reading::default());
            meter.started = true;
            meter.report(start + 2 * S, Reading::default());
            meter.report(start + 3 * S, Reading::default());
        });
        let line = "metrics interval_s=1.0 underruns=0 starvations=0";
        let notice = "metrics: frames are not measured on this display";
        assert_eq!(lines(&log), [line, notice, line, line]);
    }

    #[test]
    fn frames_lost_by_a_full_recorder_are_told() {
        let recorder = Recorder::new(std::time::Instant::now());
        for i in 0..5_000 {
            recorder.record(frame(i * 1_000));
        }
        let start = Instant::now();
        let mut meter = Meter::new(start, Reading::default());
        recorder.drain(&mut meter.tally);
        let ((), log) = logged(|| meter.report(start + S, Reading::default()));
        assert!(log.contains("frames=4096 frames_missed=904 "), "{log}");
    }

    #[test]
    fn the_share_of_the_cpu_is_that_of_one_core() {
        let ms = |ms| Some(Duration::from_millis(ms));
        assert_eq!(cpu_percent(2 * S, ms(500), ms(3_500)), Some(150.0));
        assert_eq!(cpu_percent(2 * S, ms(500), ms(400)), Some(0.0));
        assert_eq!(cpu_percent(2 * S, None, ms(400)), None);
        assert_eq!(cpu_percent(2 * S, ms(400), None), None);
        assert_eq!(cpu_percent(Duration::ZERO, ms(400), ms(500)), None);
    }

    /// Paused clock: `run` for `time`, with `each` called every second. On the half second: at the
    /// same instant as a line, the order of the two would be that of the polls.
    fn run_for(time: Duration, interval: Duration, mut each: impl FnMut(&Recorder, u64)) -> String {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .start_paused(true)
            .build()
            .unwrap();
        let recorder = Recorder::new(std::time::Instant::now());
        let status = EngineStatus::default();
        let milestones = Milestones::new(std::time::Instant::now(), || None);
        let ((), log) = logged(|| {
            runtime.block_on(async {
                let frames = async {
                    let mut ticks = tokio::time::interval_at(Instant::now() + S / 2, S);
                    let mut second = 0;
                    loop {
                        ticks.tick().await;
                        each(&recorder, second);
                        second += 1;
                        status.underruns.fetch_add(1, Relaxed);
                    }
                };
                let metrics = run(&recorder, interval, &status, &milestones);
                let both = async { tokio::join!(metrics, frames) };
                assert!(tokio::time::timeout(time, both).await.is_err());
            });
        });
        log
    }

    #[test]
    fn a_line_comes_at_each_interval() {
        let log = run_for(35 * S + S / 2, 10 * S, |_, _| {});
        let lines = lines(&log);
        assert_eq!(lines.len(), 3, "{log}");
        assert!(
            lines.iter().all(|l| l.contains("interval_s=10.0 ")),
            "{log}"
        );
        assert!(lines[1].contains("underruns=10 "), "{log}");
    }

    #[test]
    fn a_long_interval_loses_no_frame() {
        let log = run_for(301 * S, 300 * S, |recorder, second| {
            for i in 0..50 {
                recorder.record(frame(second * 1_000 + i * 20));
            }
        });
        let lines = lines(&log);
        assert_eq!(lines.len(), 1, "{log}");
        let frames = "frames=15000 moving=14999 runs=1 fps=50.0 ";
        assert!(lines[0].contains(frames), "{log}");
        assert!(!log.contains("frames_missed"), "{log}");
    }
}
