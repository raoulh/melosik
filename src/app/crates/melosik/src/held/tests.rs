use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32};

use melosik_core::RingSound;
use tokio::task::JoinSet;
use tokio::time::sleep;

use super::*;

const S: fn(u64) -> Duration = Duration::from_secs;
const SERVER: Ipv4Addr = Ipv4Addr::new(192, 0, 2, 1);

const HELD: Seen = Seen {
    missing: true,
    held: true,
    asked: 0,
    alarm: false,
};

fn looked(limit: &mut Limit, at: u64, seen: Seen) -> (Option<bool>, bool) {
    let due = limit.look(S(at), seen);
    (due.message, due.silence)
}

#[test]
fn a_track_held_for_the_whole_limit_is_silenced_and_told() {
    let mut l = Limit::default();
    assert_eq!(looked(&mut l, 100, Seen::default()), (None, false));
    assert_eq!(looked(&mut l, 101, HELD), (None, false));
    assert_eq!(looked(&mut l, 110, HELD), (None, false));
    assert_eq!(looked(&mut l, 111, HELD), (Some(true), true));
    // Counted again, without the message a touch may have closed.
    assert_eq!(looked(&mut l, 112, HELD), (None, false));
    assert_eq!(looked(&mut l, 121, HELD), (None, true));
}

#[test]
fn an_output_back_at_nine_seconds_leaves_the_music_alone() {
    let mut l = Limit::default();
    assert_eq!(looked(&mut l, 0, HELD), (None, false));
    assert_eq!(looked(&mut l, 9, Seen::default()), (None, false));
    assert_eq!(looked(&mut l, 10, HELD), (None, false));
    assert_eq!(looked(&mut l, 19, HELD), (None, false));
    assert_eq!(looked(&mut l, 20, HELD), (Some(true), true));
}

#[test]
fn the_message_goes_when_the_output_is_back_and_comes_at_the_next_absence() {
    let mut l = Limit::default();
    looked(&mut l, 0, HELD);
    assert_eq!(looked(&mut l, 10, HELD), (Some(true), true));
    let paused = Seen {
        held: false,
        ..HELD
    };
    assert_eq!(looked(&mut l, 11, paused), (None, false));
    assert_eq!(looked(&mut l, 60, paused), (None, false));
    assert_eq!(looked(&mut l, 61, Seen::default()), (Some(false), false));
    assert_eq!(looked(&mut l, 62, Seen::default()), (None, false));
    looked(&mut l, 70, HELD);
    assert_eq!(looked(&mut l, 80, HELD), (Some(true), true));
}

#[test]
fn a_play_asked_without_an_output_is_told_at_once_and_starts_a_new_count() {
    let mut l = Limit::default();
    looked(&mut l, 0, HELD);
    looked(&mut l, 10, HELD);
    let again = Seen { asked: 1, ..HELD };
    assert_eq!(looked(&mut l, 12, again), (Some(true), false));
    assert_eq!(looked(&mut l, 21, again), (None, false));
    assert_eq!(looked(&mut l, 22, again), (None, true));
    // Asked again in the middle of a count.
    let third = Seen { asked: 2, ..HELD };
    assert_eq!(looked(&mut l, 30, third), (Some(true), false));
    assert_eq!(looked(&mut l, 39, third), (None, false));
    assert_eq!(looked(&mut l, 40, third), (None, true));
}

#[test]
fn a_track_asked_before_the_output_came_back_is_not_told_at_the_next_absence() {
    let mut l = Limit::default();
    let asked = Seen { asked: 4, ..HELD };
    let back = Seen {
        asked: 4,
        ..Seen::default()
    };
    assert_eq!(looked(&mut l, 0, back), (None, false));
    assert_eq!(looked(&mut l, 1, asked), (None, false));
}

#[test]
fn nothing_counts_while_an_alarm_rings_or_is_snoozed() {
    let mut l = Limit::default();
    let ring = Seen {
        alarm: true,
        ..HELD
    };
    looked(&mut l, 0, HELD);
    for at in 5..60 {
        assert_eq!(looked(&mut l, at, ring), (None, false));
    }
    assert_eq!(looked(&mut l, 60, HELD), (None, false));
    assert_eq!(looked(&mut l, 69, HELD), (None, false));
    assert_eq!(looked(&mut l, 70, HELD), (Some(true), true));
}

fn ringing() -> Ringing {
    Ringing {
        id: "a1".into(),
        sound: RingSound::Server,
    }
}

struct Bed {
    status: Arc<EngineStatus>,
    server: watch::Sender<Option<Ipv4Addr>>,
    ringing: watch::Sender<Option<Ringing>>,
    snoozed: watch::Sender<Option<SnoozeEnd>>,
    grouped: Arc<Mutex<Result<bool, String>>>,
    /// How long the server takes to answer.
    slow_s: Arc<AtomicU32>,
    refuses: Arc<AtomicBool>,
    pauses: Arc<Mutex<Vec<Duration>>>,
    shown: Arc<Mutex<Vec<UiUpdate>>>,
    _task: JoinSet<()>,
}

impl Bed {
    /// A track is held from the start, alone, with a server that answers.
    fn new() -> Self {
        let status = Arc::new(EngineStatus::default());
        status.output_missing.store(true, Relaxed);
        status.output_held.store(true, Relaxed);
        let mut bed = Self {
            status,
            server: watch::Sender::new(Some(SERVER)),
            ringing: watch::Sender::new(None),
            snoozed: watch::Sender::new(None),
            grouped: Arc::new(Mutex::new(Ok(false))),
            slow_s: Arc::default(),
            refuses: Arc::default(),
            pauses: Arc::default(),
            shown: Arc::default(),
            _task: JoinSet::new(),
        };
        let followed = Followed {
            status: bed.status.clone(),
            server: bed.server.subscribe(),
            ringing: bed.ringing.subscribe(),
            snoozed: bed.snoozed.subscribe(),
        };
        let start = Instant::now();
        let (answer, slow) = (bed.grouped.clone(), bed.slow_s.clone());
        let grouped = move |ip| {
            assert_eq!(ip, SERVER);
            let (answer, slow) = (answer.clone(), slow.clone());
            async move {
                sleep(S(slow.load(Relaxed).into())).await;
                answer.lock().unwrap().clone()
            }
        };
        let (pauses, refuses) = (bed.pauses.clone(), bed.refuses.clone());
        let pause = move |ip| {
            assert_eq!(ip, SERVER);
            pauses.lock().unwrap().push(start.elapsed());
            let refused = refuses.load(Relaxed);
            async move { if refused { Err("busy".into()) } else { Ok(()) } }
        };
        let shown = bed.shown.clone();
        let post = move |u| shown.lock().unwrap().push(u);
        bed._task.spawn(run(followed, grouped, pause, post));
        bed
    }

    /// In whole seconds: a timer may fire a millisecond late.
    fn pauses(&self) -> Vec<u64> {
        let pauses = self.pauses.lock().unwrap();
        pauses.iter().map(Duration::as_secs).collect()
    }

    fn shown(&self) -> Vec<UiUpdate> {
        self.shown.lock().unwrap().clone()
    }
}

#[tokio::test(start_paused = true)]
async fn alone_the_server_is_paused_once_at_the_limit() {
    let bed = Bed::new();
    sleep(S(10) - LOOK / 2).await;
    assert_eq!((bed.pauses(), bed.shown()), (vec![], vec![]));
    sleep(LOOK).await;
    assert_eq!(bed.pauses(), [10]);
    assert_eq!(bed.shown(), [UiUpdate::OutputMissing(true)]);
    // Paused, the engine holds nothing any more.
    bed.status.output_held.store(false, Relaxed);
    sleep(S(60)).await;
    assert_eq!(bed.pauses(), [10]);
    bed.status.output_missing.store(false, Relaxed);
    sleep(LOOK * 2).await;
    assert_eq!(
        bed.shown(),
        [true, false].map(UiUpdate::OutputMissing).to_vec()
    );
}

#[tokio::test(start_paused = true)]
async fn in_a_group_the_message_shows_and_nobody_is_paused() {
    let bed = Bed::new();
    *bed.grouped.lock().unwrap() = Ok(true);
    sleep(S(25)).await;
    assert!(bed.pauses().is_empty());
    assert_eq!(bed.shown(), [UiUpdate::OutputMissing(true)]);
    // The group is left: the player alone is silenced once the server is asked again.
    *bed.grouped.lock().unwrap() = Ok(false);
    sleep(S(46)).await;
    assert_eq!(bed.pauses(), [70]);
    // The next question comes at the usual pace.
    sleep(S(10)).await;
    assert_eq!(bed.pauses(), [70, 80]);
}

#[tokio::test(start_paused = true)]
async fn a_play_asked_in_a_group_is_not_left_waiting_for_a_minute() {
    let bed = Bed::new();
    *bed.grouped.lock().unwrap() = Ok(true);
    sleep(S(20)).await;
    *bed.grouped.lock().unwrap() = Ok(false);
    bed.status.asked_missing.fetch_add(1, Relaxed);
    sleep(S(11)).await;
    assert_eq!(bed.pauses(), [30]);
}

#[tokio::test(start_paused = true)]
async fn a_play_asked_while_the_server_answers_keeps_its_whole_count() {
    let bed = Bed::new();
    bed.slow_s.store(3, Relaxed);
    sleep(S(12)).await;
    bed.status.asked_missing.fetch_add(1, Relaxed);
    sleep(S(9)).await;
    assert!(bed.pauses().is_empty());
    sleep(S(5)).await;
    assert_eq!(bed.pauses(), [25]);
}

#[tokio::test(start_paused = true)]
async fn an_answer_older_than_a_play_does_not_make_it_wait_for_a_minute() {
    let bed = Bed::new();
    bed.slow_s.store(3, Relaxed);
    *bed.grouped.lock().unwrap() = Ok(true);
    sleep(S(12)).await;
    bed.status.asked_missing.fetch_add(1, Relaxed);
    sleep(S(2)).await;
    // The group is left right after the answer.
    *bed.grouped.lock().unwrap() = Ok(false);
    sleep(S(12)).await;
    assert_eq!(bed.pauses(), [25]);
}

#[derive(Clone, Default)]
struct Journal(Arc<Mutex<Vec<u8>>>);

impl std::io::Write for Journal {
    fn write(&mut self, line: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().write(line)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl Journal {
    fn count(&self, what: &str) -> usize {
        let text = String::from_utf8(self.0.lock().unwrap().clone()).unwrap();
        text.lines().filter(|l| l.contains(what)).count()
    }
}

#[tokio::test(start_paused = true)]
async fn an_absence_is_told_once_in_the_journal_whatever_its_length() {
    const LINES: [&str; 3] = [
        "no server to silence",
        "the server is not silenced: no answer",
        "the group plays on",
    ];
    let journal = Journal::default();
    let writer = journal.clone();
    let _logs = tracing::subscriber::set_default(
        tracing_subscriber::fmt()
            .with_writer(move || writer.clone())
            .with_ansi(false)
            .finish(),
    );
    let bed = Bed::new();
    for absence in 1..=2 {
        bed.server.send_replace(None);
        sleep(S(100)).await;
        bed.server.send_replace(Some(SERVER));
        *bed.grouped.lock().unwrap() = Err("no answer".into());
        sleep(S(100)).await;
        *bed.grouped.lock().unwrap() = Ok(true);
        sleep(S(600)).await;
        assert_eq!(LINES.map(|l| journal.count(l)), [absence; 3]);
        bed.status.output_missing.store(false, Relaxed);
        sleep(LOOK * 2).await;
        bed.status.output_missing.store(true, Relaxed);
    }
}

#[tokio::test(start_paused = true)]
async fn an_unknown_group_pauses_nobody_and_is_asked_again() {
    let bed = Bed::new();
    *bed.grouped.lock().unwrap() = Err("no answer".into());
    sleep(S(15)).await;
    assert!(bed.pauses().is_empty());
    *bed.grouped.lock().unwrap() = Ok(false);
    sleep(S(6)).await;
    assert_eq!(bed.pauses(), [20]);
}

#[tokio::test(start_paused = true)]
async fn a_ring_or_a_snooze_is_never_paused() {
    let bed = Bed::new();
    bed.ringing.send_replace(Some(ringing()));
    sleep(S(60)).await;
    bed.snoozed
        .send_replace(Some(SnoozeEnd { hour: 7, minute: 9 }));
    bed.ringing.send_replace(None);
    sleep(S(60)).await;
    assert_eq!((bed.pauses(), bed.shown()), (vec![], vec![]));
}

#[tokio::test(start_paused = true)]
async fn an_alarm_or_the_output_that_comes_while_the_server_answers_is_left_alone() {
    for back in [true, false] {
        let bed = Bed::new();
        bed.slow_s.store(3, Relaxed);
        sleep(S(12)).await;
        if back {
            bed.status.output_missing.store(false, Relaxed);
        } else {
            bed.ringing.send_replace(Some(ringing()));
        }
        sleep(LOOK).await;
        // Taken away without waiting for the answer.
        assert_eq!(bed.shown().len(), if back { 2 } else { 1 });
        sleep(S(10)).await;
        assert!(bed.pauses().is_empty());
    }
}

#[tokio::test(start_paused = true)]
async fn an_answer_slower_than_the_count_is_not_asked_twice() {
    let bed = Bed::new();
    bed.slow_s.store(25, Relaxed);
    sleep(S(36)).await;
    assert_eq!(bed.pauses(), [35]);
}

#[tokio::test(start_paused = true)]
async fn a_pause_refused_or_without_a_server_is_tried_again() {
    let bed = Bed::new();
    bed.server.send_replace(None);
    sleep(S(15)).await;
    assert!(bed.pauses().is_empty());
    bed.server.send_replace(Some(SERVER));
    bed.refuses.store(true, Relaxed);
    sleep(S(16)).await;
    assert_eq!(bed.pauses(), [20, 30]);
}

#[tokio::test]
async fn a_server_that_does_not_answer_tells_no_group() {
    let port = {
        let listener = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        listener.local_addr().unwrap().port()
    };
    let mac = Mac([2, 0, 0, 0, 0, 1]);
    let told = super::grouped(Ipv4Addr::LOCALHOST, port, mac).await;
    assert!(told.is_err());
}
