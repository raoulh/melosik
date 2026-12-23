use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use tempfile::TempDir;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

use super::*;

/// Silence, quiet, loud, quiet: four parts of 1.28 s.
const FLAC: &[u8] = include_bytes!("../../../melosik-player/tests/fixtures/steps.flac");
const STEPS: Duration = Duration::from_millis(5120);
const WAIT: Duration = Duration::from_secs(20);
const CHUNK: usize = 16 << 10;

fn source(track: i64) -> Source {
    Source {
        key: WaveformKey {
            url: format!("file:///music/{track}.flac"),
            duration: STEPS,
        },
        track,
    }
}

/// A loud PCM file of `seconds`, long enough not to fit in the pipe.
fn wav(seconds: u32) -> Vec<u8> {
    let len = 44_100 * 4 * seconds;
    let mut file = b"RIFF".to_vec();
    file.extend((36 + len).to_le_bytes());
    file.extend(b"WAVEfmt ");
    file.extend(16_u32.to_le_bytes());
    file.extend([1, 0, 2, 0]);
    file.extend(44_100_u32.to_le_bytes());
    file.extend((44_100_u32 * 4).to_le_bytes());
    file.extend([4, 0, 16, 0]);
    file.extend(b"data");
    file.extend(len.to_le_bytes());
    file.extend((0..len).map(|i| if i % 2 == 0 { 0 } else { 0x20 }));
    file
}

#[derive(Clone)]
enum Tail {
    End,
    Fail,
    /// The server sends nothing more.
    Hold,
}

#[derive(Clone)]
struct Reply {
    answer: Result<(), TransportError>,
    file: Vec<u8>,
    tail: Tail,
}

fn file(file: &[u8]) -> Reply {
    Reply {
        answer: Ok(()),
        file: file.to_vec(),
        tail: Tail::End,
    }
}

/// Answers each download with the next reply, the last one again and again.
struct Lms {
    replies: Mutex<Vec<Reply>>,
    asked: UnboundedSender<String>,
    left: UnboundedSender<()>,
    sent: Arc<AtomicUsize>,
}

struct Body {
    reply: Reply,
    at: usize,
    left: UnboundedSender<()>,
    sent: Arc<AtomicUsize>,
}

impl Drop for Body {
    fn drop(&mut self) {
        let _ = self.left.send(());
    }
}

impl Download for Lms {
    type Body = Body;

    async fn download(&self, path: &str) -> Result<Body, TransportError> {
        self.asked.send(path.to_owned()).unwrap();
        let reply = {
            let mut replies = self.replies.lock().unwrap();
            if replies.len() > 1 {
                replies.remove(0)
            } else {
                replies[0].clone()
            }
        };
        reply.answer.clone()?;
        Ok(Body {
            reply,
            at: 0,
            left: self.left.clone(),
            sent: self.sent.clone(),
        })
    }
}

impl Chunks for Body {
    type Chunk = Vec<u8>;

    async fn chunk(&mut self) -> Result<Option<Vec<u8>>, TransportError> {
        let left = &self.reply.file[self.at..];
        if left.is_empty() {
            return match self.reply.tail {
                Tail::End => Ok(None),
                Tail::Fail => Err(TransportError::Empty),
                Tail::Hold => std::future::pending().await,
            };
        }
        let chunk = left[..left.len().min(CHUNK)].to_vec();
        self.at += chunk.len();
        self.sent.fetch_add(chunk.len(), Ordering::SeqCst);
        Ok(Some(chunk))
    }
}

struct Rig {
    /// Dropped first: the worker ends before its folder goes.
    thread: WaveformThread,
    waves: Waveforms,
    delivered: UnboundedReceiver<(WaveformKey, Waveform)>,
    lms: Arc<Lms>,
    asked: UnboundedReceiver<String>,
    /// One per download dropped or read to its end.
    left: UnboundedReceiver<()>,
    dir: Arc<TempDir>,
}

fn rig(replies: impl IntoIterator<Item = Reply>, gate: Gate) -> Rig {
    let dir = Arc::new(tempfile::tempdir().unwrap());
    rig_in(dir, replies, gate)
}

fn rig_in(dir: Arc<TempDir>, replies: impl IntoIterator<Item = Reply>, gate: Gate) -> Rig {
    let (deliver, delivered) = unbounded_channel();
    let (asked_tx, asked) = unbounded_channel();
    let (left_tx, left) = unbounded_channel();
    let timing = Timing {
        delay: Duration::ZERO,
        poll: Duration::from_millis(1),
    };
    let deliver = Box::new(move |key, levels| {
        let _ = deliver.send((key, levels));
    });
    let cache = WaveformCache::new(dir.path());
    let thread = WaveformThread::with_timing(cache, gate, deliver, timing).unwrap();
    Rig {
        waves: thread.handle(),
        thread,
        delivered,
        lms: Arc::new(Lms {
            replies: Mutex::new(replies.into_iter().collect()),
            asked: asked_tx,
            left: left_tx,
            sent: Arc::default(),
        }),
        asked,
        left,
        dir,
    }
}

fn open() -> Gate {
    Box::new(|| true)
}

impl Rig {
    /// Runs the downloads beside `test`, which cannot take for ever.
    async fn served<T>(&mut self, test: impl AsyncFnOnce(&mut Self) -> T) -> T {
        let (waves, lms) = (self.waves.clone(), self.lms.clone());
        tokio::select! {
            () = waves.serve(&*lms) => panic!("the downloads stopped"),
            got = tokio::time::timeout(WAIT, test(self)) => got.expect("nothing came"),
        }
    }

    async fn done(&self) {
        let done = async {
            while self.thread.shared.lock().job.as_ref().unwrap().phase != Phase::Done {
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
        };
        tokio::time::timeout(WAIT, done).await.expect("never done");
    }

    /// What the cache holds for `track`, once the worker has ended.
    fn kept(self, track: i64) -> Option<Kept> {
        drop(self.thread);
        assert!(self.delivered.is_empty(), "levels nobody expected");
        WaveformCache::new(self.dir.path()).get(&source(track).key)
    }
}

#[tokio::test]
async fn a_track_gives_its_levels_once() {
    let mut r = rig([file(FLAC)], open());
    r.waves.current(Some(source(12)), true);
    let (key, levels) = r.served(async |r| r.delivered.recv().await.unwrap()).await;
    assert_eq!(key, source(12).key);
    assert_eq!((levels.levels()[10], levels.levels()[160]), (0, 255));
    assert_eq!(r.asked.try_recv().unwrap(), "/music/12/download");
    let dir = r.dir.clone();
    assert_eq!(r.kept(12), Some(Kept::Levels(levels.clone())));

    // Another start of the app: no download, and none is waited for.
    let mut again = rig_in(dir, [file(b"")], Box::new(|| false));
    again.waves.current(Some(source(12)), true);
    let got = tokio::time::timeout(WAIT, again.delivered.recv()).await;
    assert_eq!(got.unwrap(), Some((source(12).key, levels)));
    assert!(again.asked.try_recv().is_err());
}

#[tokio::test]
async fn what_cannot_work_is_stored_and_not_tried_again() {
    let missing = Reply {
        answer: Err(TransportError::Status(404)),
        ..file(b"")
    };
    for (what, reply) in [
        ("no file", missing),
        ("format", file(&[7; 100_000])),
        ("length", file(&wav(20))),
        ("cut file", file(&FLAC[..FLAC.len() / 4])),
    ] {
        let mut r = rig([reply], open());
        r.waves.current(Some(source(1)), true);
        r.served(async |r| r.done().await).await;
        let dir = r.dir.clone();
        assert_eq!(r.kept(1), Some(Kept::Never), "{what}");

        let mut again = rig_in(dir, [file(FLAC)], open());
        again.waves.current(Some(source(1)), true);
        again.served(async |r| r.done().await).await;
        assert!(again.asked.try_recv().is_err(), "{what}");
    }
}

#[tokio::test]
async fn a_network_error_stores_nothing_and_the_track_is_tried_again() {
    let refused = Reply {
        answer: Err(TransportError::Connect("refused".into())),
        ..file(b"")
    };
    let cut = Reply {
        tail: Tail::Fail,
        ..file(&FLAC[..FLAC.len() / 2])
    };
    for broken in [refused, cut] {
        let mut r = rig([broken, file(FLAC)], open());
        r.waves.current(Some(source(1)), true);
        r.served(async |r| {
            r.done().await;
            let kept = WaveformCache::new(r.dir.path()).get(&source(1).key);
            assert_eq!(kept, None);
            assert!(r.delivered.is_empty());
            r.waves.current(None, true);
            r.waves.current(Some(source(1)), true);
            assert_eq!(r.delivered.recv().await.unwrap().0, source(1).key);
        })
        .await;
    }
}

#[tokio::test]
async fn a_track_change_cuts_the_analysis_and_its_download() {
    let held = Reply {
        tail: Tail::Hold,
        ..file(&FLAC[..FLAC.len() / 2])
    };
    let mut r = rig([held, file(FLAC)], open());
    r.waves.current(Some(source(1)), true);
    r.served(async |r| {
        assert_eq!(r.asked.recv().await.unwrap(), "/music/1/download");
        assert!(r.left.is_empty());
        r.waves.current(Some(source(2)), true);
        r.left.recv().await.unwrap();
        assert_eq!(r.delivered.recv().await.unwrap().0, source(2).key);
    })
    .await;
    assert_eq!(r.kept(1), None);
}

#[tokio::test]
async fn the_download_stops_with_an_analysis_that_gives_up() {
    let held = Reply {
        tail: Tail::Hold,
        ..file(&[7; 200_000])
    };
    let mut r = rig([held], open());
    r.waves.current(Some(source(1)), true);
    r.served(async |r| r.left.recv().await.unwrap()).await;
    assert_eq!(r.kept(1), Some(Kept::Never));
}

#[tokio::test]
async fn a_session_that_ends_ends_its_analysis() {
    let held = Reply {
        tail: Tail::Hold,
        ..file(&FLAC[..FLAC.len() / 2])
    };
    let mut r = rig([held], open());
    r.waves.current(Some(source(1)), true);
    r.served(async |r| r.asked.recv().await.unwrap()).await;
    r.done().await;
    assert_eq!(r.kept(1), None);
}

#[tokio::test]
async fn the_analysis_and_its_download_wait_at_a_closed_gate() {
    let calm = Arc::new(AtomicBool::new(true));
    let looks = Arc::new(AtomicUsize::new(0));
    let gate = {
        let (calm, looks) = (calm.clone(), looks.clone());
        // Closes by itself in the middle of the file.
        Box::new(move || {
            if looks.fetch_add(1, Ordering::SeqCst) == 3 {
                calm.store(false, Ordering::SeqCst);
            }
            calm.load(Ordering::SeqCst)
        })
    };
    let pcm = wav(5);
    let mut r = rig([file(&pcm)], gate);
    r.waves.current(Some(source(1)), true);
    r.served(async |r| {
        while looks.load(Ordering::SeqCst) < 30 {
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
        let sent = r.lms.sent.load(Ordering::SeqCst);
        assert!(sent > 0 && sent < pcm.len() / 2, "{sent} bytes");
        assert!(r.delivered.is_empty());
        calm.store(true, Ordering::SeqCst);
        r.delivered.recv().await.unwrap();
    })
    .await;
}

#[tokio::test]
async fn a_panic_ends_only_its_analysis() {
    let looks = AtomicUsize::new(0);
    let gate = Box::new(move || {
        assert_ne!(looks.fetch_add(1, Ordering::SeqCst), 2, "a decoder bug");
        true
    });
    let mut r = rig([file(FLAC)], gate);
    r.waves.current(Some(source(1)), true);
    r.served(async |r| {
        r.done().await;
        r.waves.current(Some(source(2)), true);
        assert_eq!(r.delivered.recv().await.unwrap().0, source(2).key);
    })
    .await;
    assert_eq!(r.kept(1), Some(Kept::Never));
}

#[test]
fn levels_of_the_previous_track_are_neither_delivered_nor_stored() {
    let mut r = rig([file(FLAC)], Box::new(|| false));
    r.waves.current(Some(source(1)), true);
    let turn = r.thread.shared.lock().turn;
    r.waves.current(Some(source(2)), true);
    let levels = Kept::Levels(Waveform::new([9; Waveform::LEVELS]));
    let shared = &r.thread.shared;
    assert_eq!(shared.finish(turn, Some(&levels)), None);
    assert!(r.delivered.try_recv().is_err());
    let turn = shared.lock().turn;
    assert_eq!(shared.finish(turn, Some(&levels)), Some(()));
    assert_eq!(r.delivered.try_recv().unwrap().0, source(2).key);
}

fn job(started: Option<Instant>, phase: Phase) -> State {
    State {
        job: Some(Job {
            source: source(1),
            started,
            phase,
        }),
        ..State::default()
    }
}

#[test]
fn an_analysis_starts_five_seconds_after_its_track() {
    let start = Instant::now();
    let state = job(Some(start), Phase::Waiting);
    let after = |ms| state.step(start + Duration::from_millis(ms), TIMING, &open());
    assert_eq!(after(0), Step::Pause(Duration::from_secs(5)));
    assert_eq!(after(4999), Step::Pause(Duration::from_millis(1)));
    assert_eq!(after(5000), Step::Analyse(source(1).key));
}

#[test]
fn a_closed_gate_is_looked_at_twice_per_second() {
    let start = Instant::now();
    let state = job(Some(start), Phase::Waiting);
    let step = state.step(start + TIMING.delay, TIMING, &(Box::new(|| false) as Gate));
    assert_eq!(step, Step::Pause(Duration::from_millis(500)));
}

#[test]
fn nothing_to_compute_wakes_nobody() {
    let start = Instant::now();
    for state in [
        State::default(),
        job(None, Phase::Waiting),
        job(Some(start), Phase::Done),
    ] {
        let gate: Gate = Box::new(|| panic!("the gate is not looked at"));
        assert_eq!(state.step(start + WAIT, TIMING, &gate), Step::Idle);
    }
}

#[test]
fn the_delay_runs_from_the_start_of_the_track() {
    let r = rig([file(FLAC)], Box::new(|| false));
    let started = || r.thread.shared.lock().job.as_ref().unwrap().started;
    let start = Instant::now();
    let after = |s| start + Duration::from_secs(s);
    r.waves.current_at(Some(source(1)), true, start);
    let turn = r.thread.shared.lock().turn;
    r.waves.current_at(Some(source(1)), true, after(3));
    assert_eq!(started(), Some(start), "the same track announced again");
    r.waves.current_at(Some(source(1)), false, after(4));
    assert_eq!(started(), None);
    r.waves.current_at(Some(source(1)), true, after(9));
    assert_eq!(started(), Some(after(9)));
    assert_eq!(r.thread.shared.lock().turn, turn);
    r.waves.current_at(Some(source(2)), true, after(10));
    assert_eq!(started(), Some(after(10)));
}

#[test]
fn a_stream_is_calm_from_half_full_or_once_received() {
    let calm = |fill, size, received| {
        let status = EngineStatus::default();
        status.stream_fill.store(fill, Relaxed);
        status.stream_size.store(size, Relaxed);
        status.stream_received.store(received, Relaxed);
        stream_calm(&status)
    };
    assert!(!calm(49, 100, false));
    assert!(calm(50, 100, false));
    assert!(calm(49, 100, true));
    assert!(!calm(u32::MAX / 2, u32::MAX, false));
}

#[tokio::test]
async fn an_analysis_in_progress_does_not_hold_the_end_of_the_app() {
    let held = Reply {
        tail: Tail::Hold,
        ..file(&FLAC[..FLAC.len() / 2])
    };
    let mut r = rig([held], open());
    r.waves.current(Some(source(1)), true);
    let (waves, lms) = (r.waves.clone(), r.lms.clone());
    let end = async {
        r.asked.recv().await.unwrap();
        drop(r.thread);
        waves.current(Some(source(2)), true);
    };
    let both = async { tokio::join!(waves.serve(&*lms), end) };
    tokio::time::timeout(WAIT, both).await.expect("still there");
    assert!(r.asked.is_empty() && r.delivered.is_empty());
}

#[test]
fn an_alarm_that_rings_closes_the_gate() {
    let ringing = Ringing::default();
    let gate = gate(Arc::default(), ringing.clone());
    assert!(gate(), "before the alarm runs");
    let (alarm, rung) = watch::channel(None);
    ringing.set(rung).unwrap();
    assert!(gate());
    alarm.send_replace(Some("a1".to_owned()));
    assert!(!gate());
    alarm.send_replace(None);
    assert!(gate());
}

#[test]
fn a_late_stream_closes_the_gate() {
    let status = Arc::new(EngineStatus::default());
    status.stream_size.store(100, Relaxed);
    let gate = gate(status.clone(), Ringing::default());
    assert!(!gate());
    status.stream_fill.store(50, Relaxed);
    assert!(gate());
}

#[test]
fn only_a_whole_library_file_with_a_length_has_a_source() {
    let of = |id, url: Option<&str>, duration| {
        Source::of(&Track {
            id,
            url: url.map(str::to_owned),
            duration,
            ..Track::default()
        })
    };
    let (url, long) = (Some("file:///music/1.flac"), Some(STEPS));
    assert_eq!(of(Some(1), url, long), Some(source(1)));
    let hash = Some("file:///music/No%231.flac");
    assert!(of(Some(1), hash, long).is_some());

    assert_eq!(of(None, url, long), None);
    assert_eq!(of(Some(-94_000), url, long), None, "a remote track");
    assert_eq!(of(Some(1), None, long), None);
    assert_eq!(of(Some(1), Some("http://radio/stream"), long), None);
    assert_eq!(of(Some(1), url, None), None);
    assert_eq!(of(Some(1), url, Some(Duration::ZERO)), None);
    let cue = Some("file:///music/album.flac#0-185.2");
    assert_eq!(of(Some(1), cue, long), None);
}
