use std::sync::{Arc, Mutex};

use futures_util::stream;
use melosik_hal::ChunkStream;
use melosik_testkit::fake::FakeStatusPort;

use super::*;

/// A status line of the bridge: its event if any, its state, then its underruns, overruns,
/// resets and failed I2C transfers.
fn line(event: &str, state: &str, counters: [u32; 4]) -> String {
    let event = match event {
        "" => String::new(),
        event => format!(" event={event}"),
    };
    let [underruns, overruns, resets, i2c] = counters;
    format!(
        "t=12.345{event} amp=0x2d state={state} errors=0x08 (bit 3 undervoltage) error-line=low \
         underruns={underruns} overruns={overruns} resets={resets} i2c-failed={i2c} version=1.2.0"
    )
}

/// The log rule on a clock moved by hand.
struct Bench {
    log: AmpLog,
    start: Instant,
}

impl Bench {
    fn new() -> Self {
        Self {
            log: AmpLog::default(),
            start: Instant::now(),
        }
    }

    fn at(&mut self, second: u64, line: &str) -> Option<Entry> {
        let status = AmpStatus::parse(line).expect(line);
        self.log
            .read(&status, self.start + Duration::from_secs(second))
    }

    /// Reads one line a second, and gives what was told with its second.
    fn each_second(
        &mut self,
        seconds: std::ops::Range<u64>,
        line: impl Fn(u64) -> String,
    ) -> Vec<(u64, Entry)> {
        seconds
            .filter_map(|s| Some((s, self.at(s, &line(s))?)))
            .collect()
    }
}

fn warn(reasons: &str, state: &str) -> Entry {
    Entry::Warn(format!(
        "amplifier: {reasons}; state {state}, errors 0x08 (bit 3 undervoltage), error line low"
    ))
}

fn ok_again() -> Entry {
    Entry::Info("amplifier: ok again".into())
}

#[test]
fn a_healthy_amplifier_says_nothing() {
    let mut bench = Bench::new();
    for (second, state) in ["ok", "off", "ok", "resting", "ok"].iter().enumerate() {
        assert_eq!(bench.at(second as u64, &line("", state, [0; 4])), None);
    }
    for event in ["starting", "started", "stopped", "found", "rate 44100"] {
        assert_eq!(bench.at(9, &line(event, "ok", [0; 4])), None, "{event}");
    }
}

#[test]
fn a_lasting_fault_is_told_once_and_its_end_once() {
    for state in ["fault", "missing"] {
        let mut bench = Bench::new();
        let told = bench.each_second(0..1000, |s| {
            let now = if (5..900).contains(&s) { state } else { "ok" };
            line("", now, [0; 4])
        });
        assert_eq!(told, [(5, warn(state, state)), (900, ok_again())]);
    }
}

#[test]
fn a_fault_already_there_at_the_first_line_is_told() {
    let mut bench = Bench::new();
    let first = bench.at(0, &line("", "fault", [7, 0, 3, 2]));
    assert_eq!(first, Some(warn("fault", "fault")));
}

#[test]
fn a_fault_told_by_its_event_is_not_told_again_by_the_state() {
    let mut bench = Bench::new();
    let event = line("fault", "ok", [0; 4]);
    assert_eq!(bench.at(0, &event), Some(warn("fault", "ok")));
    for second in 1..200 {
        assert_eq!(bench.at(second, &line("", "fault", [0; 4])), None);
    }
    assert_eq!(bench.at(200, &line("", "ok", [0; 4])), Some(ok_again()));
}

#[test]
fn an_event_is_told_when_the_state_stays_ok() {
    for event in [
        "error line fell",
        "amplifier reset",
        "I2C failed during error-line check",
    ] {
        let mut bench = Bench::new();
        assert_eq!(bench.at(0, &line("", "ok", [0; 4])), None);
        let told = bench.at(1, &line(event, "ok", [0; 4]));
        assert_eq!(told, Some(warn(event, "ok")));
        assert_eq!(bench.at(2, &line("", "ok", [0; 4])), None, "{event}");
    }
}

#[test]
fn an_amplifier_that_starts_again_after_an_event_is_told() {
    let mut bench = Bench::new();
    let reset = line("amplifier reset", "off", [0; 4]);
    assert_eq!(bench.at(0, &reset), Some(warn("amplifier reset", "off")));
    assert_eq!(bench.at(1, &line("", "off", [0; 4])), None);
    assert_eq!(bench.at(2, &line("", "ok", [0; 4])), Some(ok_again()));
    assert_eq!(bench.at(3, &line("", "ok", [0; 4])), None);
}

#[test]
fn an_event_that_repeats_is_told_once_a_minute_with_how_many() {
    let mut bench = Bench::new();
    let told = bench.each_second(0..100, |_| line("error line fell", "ok", [0; 4]));
    let again = warn("error line fell (60 times)", "ok");
    assert_eq!(told, [(0, warn("error line fell", "ok")), (60, again)]);
}

#[test]
fn a_counter_that_rises_every_second_is_told_once_a_minute_with_its_gain() {
    for (i, name) in ["underruns", "overruns", "resets", "i2c-failed"]
        .into_iter()
        .enumerate()
    {
        let mut bench = Bench::new();
        let told = bench.each_second(0..125, |s| {
            let mut counters = [0; 4];
            counters[i] = 100 + s as u32;
            line("", "ok", counters)
        });
        let want = [
            (1, warn(&format!("{name} 101 (+1)"), "ok")),
            (61, warn(&format!("{name} 161 (+60)"), "ok")),
            (121, warn(&format!("{name} 221 (+60)"), "ok")),
        ];
        assert_eq!(told, want);
    }
}

#[test]
fn a_counter_that_stopped_within_the_minute_is_still_told() {
    let mut bench = Bench::new();
    let told = bench.each_second(0..200, |s| line("", "ok", [s.min(10) as u32, 0, 0, 0]));
    let want = [
        (1, warn("underruns 1 (+1)", "ok")),
        (61, warn("underruns 10 (+9)", "ok")),
    ];
    assert_eq!(told, want);
}

#[test]
fn a_counter_that_goes_down_is_a_bridge_that_restarted() {
    let mut bench = Bench::new();
    assert_eq!(bench.at(0, &line("", "ok", [50, 40, 30, 20])), None);
    assert_eq!(bench.at(1, &line("", "ok", [0; 4])), None);
    let told = bench.at(2, &line("", "ok", [2, 0, 0, 0]));
    assert_eq!(told, Some(warn("underruns 2 (+2)", "ok")));
}

#[test]
fn an_amplifier_without_supply_is_told_once_whatever_its_tries() {
    let mut bench = Bench::new();
    assert_eq!(bench.at(0, &line("", "ok", [0; 4])), None);
    let told = bench.each_second(1..3600, |s| {
        let failed = [0, 0, 0, s as u32];
        match s % 3 {
            0 => line("I2C failed during start", "off", failed),
            1 => line("", "missing", failed),
            _ => line("starting", "off", failed),
        }
    });
    assert_eq!(told, [(1, warn("missing", "missing"))]);
    let back = bench.at(3600, &line("", "ok", [0, 0, 0, 3600]));
    assert_eq!(back, Some(ok_again()));
    let failed = bench.at(3700, &line("", "ok", [0, 0, 0, 3601]));
    assert_eq!(failed, Some(warn("i2c-failed 3601 (+1)", "ok")));
}

#[test]
fn a_transfer_that_fails_during_a_fault_is_told() {
    let mut bench = Bench::new();
    assert!(bench.at(0, &line("", "fault", [0; 4])).is_some());
    let told = bench.at(1, &line("", "fault", [0, 0, 0, 1]));
    assert_eq!(told, Some(warn("i2c-failed 1 (+1)", "fault")));
}

#[test]
fn an_event_during_a_fault_is_told_once_a_minute_with_how_many() {
    let mut bench = Bench::new();
    assert!(bench.at(0, &line("", "fault", [0; 4])).is_some());
    let told = bench.each_second(1..100, |_| line("error line fell", "fault", [0; 4]));
    let want = [
        (1, warn("error line fell", "fault")),
        (61, warn("error line fell (60 times)", "fault")),
    ];
    assert_eq!(told, want);
}

#[test]
fn a_state_of_a_later_firmware_is_written_as_received_and_bounded() {
    let long = "x".repeat(500);
    for (state, written) in [
        ("cooling down", "cooling down"),
        (long.as_str(), &long[..32]),
    ] {
        let mut bench = Bench::new();
        let told = bench.at(0, &line("error line fell", state, [0; 4]));
        assert_eq!(told, Some(warn("error line fell", written)));
    }
}

#[test]
fn a_line_that_brings_several_troubles_is_told_once() {
    let mut bench = Bench::new();
    assert_eq!(bench.at(0, &line("", "ok", [0; 4])), None);
    let told = bench.at(1, &line("error line fell", "fault", [3, 0, 1, 0]));
    let reasons = "fault, error line fell, underruns 3 (+3), resets 1 (+1)";
    assert_eq!(told, Some(warn(reasons, "fault")));
}

#[test]
fn a_fault_that_comes_and_goes_is_told_once_a_minute() {
    let mut bench = Bench::new();
    let told = bench.each_second(0..70, |s| {
        line("", if s % 2 == 0 { "fault" } else { "ok" }, [0; 4])
    });
    let want = [
        (0, warn("fault", "fault")),
        (1, ok_again()),
        (60, warn("fault (30 times)", "fault")),
        (61, ok_again()),
    ];
    assert_eq!(told, want);
}

type Opened = io::Result<Box<dyn StatusPort>>;
type Script = Vec<Result<Vec<u8>, io::ErrorKind>>;

fn port(chunks: Script) -> Opened {
    Ok(Box::new(FakeStatusPort::new(chunks)))
}

/// Gives each text after its wait in seconds, then closes.
struct Slow(Vec<(u64, String)>);

impl StatusPort for Slow {
    fn chunks(self: Box<Self>) -> ChunkStream {
        Box::pin(stream::iter(self.0).then(|(wait, text)| async move {
            sleep(Duration::from_secs(wait)).await;
            Ok(text.into_bytes())
        }))
    }
}

fn slow(texts: impl IntoIterator<Item = (u64, String)>) -> Opened {
    Ok(Box::new(Slow(texts.into_iter().collect())))
}

/// Opens from a list of results; past the end, the port stays absent.
fn opener(results: Vec<Opened>) -> (Opener, Arc<Mutex<u32>>) {
    let calls = Arc::new(Mutex::new(0));
    let counted = calls.clone();
    let mut results = results.into_iter();
    let open: Opener = Box::new(move || {
        *counted.lock().unwrap() += 1;
        results.next().unwrap_or_else(absent)
    });
    (open, calls)
}

fn absent() -> Opened {
    Err(io::ErrorKind::NotFound.into())
}

fn says(event: &str, state: &str) -> Opened {
    port(vec![Ok(format!("{}\n", line(event, state, [0; 4])).into())])
}

/// Follows the port for `time` of a paused clock, and returns the lines it logged, without their
/// date and target.
fn followed(open: Opener, time: Duration) -> Vec<String> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .start_paused(true)
        .build()
        .unwrap();
    let (_, log) = crate::tests::logged(|| {
        runtime.block_on(async {
            let follow = follow("audio.status_port /dev/amp".into(), open);
            tokio::time::timeout(time, follow).await
        })
    });
    log.lines()
        .map(|line| {
            let (head, text) = line.split_once(" melosik::amp_log: ").expect(line);
            format!("{} {text}", head.split_whitespace().last().unwrap())
        })
        .collect()
}

const GONE: &str =
    "WARN audio.status_port /dev/amp: lost: the port has closed; tried again every 2s";

#[test]
fn an_absent_port_is_tried_every_two_seconds_and_told_once() {
    let (open, calls) = opener(vec![]);
    let log = followed(open, Duration::from_secs(3601));
    assert_eq!(
        log,
        ["WARN audio.status_port /dev/amp: entity not found; tried again every 2s"]
    );
    assert_eq!(*calls.lock().unwrap(), 1801);
}

#[test]
fn a_port_that_comes_back_is_told_once_it_speaks() {
    let (open, _) = opener(vec![
        says("", "ok"),
        absent(),
        port(vec![Ok(b"\nnot a status line\n".to_vec())]),
        says("", "ok"),
    ]);
    let log = followed(open, Duration::from_secs(30));
    assert_eq!(log, [GONE, "INFO audio.status_port /dev/amp: back"]);
}

#[test]
fn a_port_that_keeps_going_is_told_once_a_minute() {
    let (open, _) = opener((0..45).map(|_| says("", "ok")).collect());
    let back = "INFO audio.status_port /dev/amp: back";
    let log = followed(open, Duration::from_secs(89));
    assert_eq!(log, [GONE, back, GONE, back]);
}

#[test]
fn a_port_that_fails_is_opened_again() {
    let (open, calls) = opener(vec![port(vec![Err(io::ErrorKind::BrokenPipe)])]);
    let log = followed(open, Duration::from_secs(3));
    assert_eq!(
        log,
        ["WARN audio.status_port /dev/amp: lost: broken pipe; tried again every 2s"]
    );
    assert_eq!(*calls.lock().unwrap(), 2);
}

const SILENT: &str = "WARN audio.status_port /dev/amp: open, but no status line for 10s";

#[test]
fn an_open_port_without_a_word_is_told_once_each_time_it_opens() {
    let mute = || slow([(3600, String::new())]);
    let (open, _) = opener(vec![mute(), mute()]);
    let log = followed(open, Duration::from_secs(7300));
    assert_eq!(log, [SILENT, GONE, SILENT]);
}

#[test]
fn only_a_status_line_ends_the_silence() {
    let status = || format!("{}\n", line("", "ok", [0; 4]));
    let (open, _) = opener(vec![slow((0..20).map(|_| (9, status())))]);
    assert_eq!(followed(open, Duration::from_secs(300)), [GONE]);
    let (open, _) = opener(vec![slow([(9, status()), (11, status())])]);
    assert_eq!(followed(open, Duration::from_secs(300)), [SILENT, GONE]);
    let (open, _) = opener(vec![slow((0..30).map(|_| (1, "noise\n".into())))]);
    assert_eq!(followed(open, Duration::from_secs(300)), [SILENT, GONE]);
}

#[test]
fn the_errors_reach_the_log_whatever_the_chunks() {
    let text = format!(
        "{}\n{}\n{}\n",
        &line("", "fault", [0; 4])[30..],
        line("", "fault", [0; 4]),
        line("", "ok", [0; 4]),
    );
    let chunks = text.as_bytes().chunks(7).map(|c| Ok(c.to_vec())).collect();
    let (open, _) = opener(vec![port(chunks)]);
    let log = followed(open, Duration::from_secs(1));
    let fault = "WARN amplifier: fault; state fault, errors 0x08 (bit 3 undervoltage), \
                 error line low";
    assert_eq!(log, [fault, "INFO amplifier: ok again", GONE]);
}

#[test]
fn a_fault_that_outlasts_the_port_is_not_told_again() {
    let (open, _) = opener(vec![says("", "fault"), says("", "fault"), says("", "ok")]);
    let log = followed(open, Duration::from_secs(5));
    assert_eq!(log.iter().filter(|l| l.contains("fault")).count(), 1);
    assert_eq!(log.last().unwrap(), "INFO amplifier: ok again");
}

#[tokio::test]
async fn without_a_path_nothing_runs() {
    let mut tasks = JoinSet::new();
    start(&mut tasks, None);
    assert!(tasks.is_empty());
    let dir = tempfile::tempdir().unwrap();
    start(&mut tasks, Some(dir.path().join("absent")));
    assert_eq!(tasks.len(), 1);
}
