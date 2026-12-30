use std::ops::Deref;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{OnceLock, mpsc};

use melosik_core::{RingSound, SettingChange};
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
    chunk: usize,
    tail: Tail,
}

fn file(file: &[u8]) -> Reply {
    Reply {
        answer: Ok(()),
        file: file.to_vec(),
        chunk: CHUNK,
        tail: Tail::End,
    }
}

/// Half of the track, then nothing more.
fn held() -> Reply {
    Reply {
        tail: Tail::Hold,
        ..file(&FLAC[..FLAC.len() / 2])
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
        let chunk = left[..left.len().min(self.reply.chunk)].to_vec();
        self.at += chunk.len();
        self.sent.fetch_add(chunk.len(), Ordering::SeqCst);
        Ok(Some(chunk))
    }
}

/// Fails its test when the worker does not end, where a plain join would hang.
struct Thread(Option<WaveformThread>);

impl Deref for Thread {
    type Target = WaveformThread;

    fn deref(&self) -> &WaveformThread {
        self.0.as_ref().unwrap()
    }
}

impl Drop for Thread {
    fn drop(&mut self) {
        let thread = self.0.take();
        let ended = in_time(move || drop(thread));
        if !std::thread::panicking() {
            assert!(ended, "the waveform thread never ends");
        }
    }
}

/// False when `act` takes for ever; its thread is then left behind.
fn in_time(act: impl FnOnce() + Send + 'static) -> bool {
    let (done, end) = mpsc::channel();
    std::thread::spawn(move || {
        act();
        let _ = done.send(());
    });
    end.recv_timeout(WAIT).is_ok()
}

struct Rig {
    /// Dropped first: the worker ends before its folder goes.
    thread: Thread,
    waves: Waveforms,
    delivered: UnboundedReceiver<(WaveformKey, Waveform)>,
    lms: Arc<Lms>,
    asked: UnboundedReceiver<String>,
    /// One per download dropped or read to its end.
    left: UnboundedReceiver<()>,
    dir: Arc<TempDir>,
}

/// No delay, and a gate looked at often.
const FAST: Timing = Timing {
    delay: Duration::ZERO,
    poll: Duration::from_millis(1),
};

fn temp() -> Arc<TempDir> {
    Arc::new(tempfile::tempdir().unwrap())
}

fn rig(replies: impl IntoIterator<Item = Reply>, gate: Gate) -> Rig {
    rig_in(temp(), replies, gate)
}

fn rig_in(dir: Arc<TempDir>, replies: impl IntoIterator<Item = Reply>, gate: Gate) -> Rig {
    let r = rig_off(dir, replies, gate);
    r.waves.enable(true);
    r
}

/// The setting is off.
fn rig_off(dir: Arc<TempDir>, replies: impl IntoIterator<Item = Reply>, gate: Gate) -> Rig {
    let cache = WaveformCache::new(dir.path());
    rig_of(dir, replies, |deliver| {
        let deliver = Box::new(move |key, levels| {
            let _ = deliver.send((key, levels));
        });
        WaveformThread::spawn(cache, gate, deliver, FAST).unwrap()
    })
}

fn rig_of(
    dir: Arc<TempDir>,
    replies: impl IntoIterator<Item = Reply>,
    start: impl FnOnce(UnboundedSender<(WaveformKey, Waveform)>) -> WaveformThread,
) -> Rig {
    let (deliver, delivered) = unbounded_channel();
    let (asked_tx, asked) = unbounded_channel();
    let (left_tx, left) = unbounded_channel();
    let thread = start(deliver);
    Rig {
        waves: thread.handle(),
        thread: Thread(Some(thread)),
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

/// Long enough for a thread that has to do nothing to be seen doing something.
async fn a_moment() {
    tokio::time::sleep(Duration::from_millis(30)).await;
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

    fn phase(&self) -> Phase {
        self.waves.shared.lock().job.as_ref().unwrap().phase
    }

    async fn reaches(&self, phase: Phase) {
        let reached = async {
            while self.phase() != phase {
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
        };
        let reached = tokio::time::timeout(WAIT, reached).await;
        reached.unwrap_or_else(|_| panic!("{:?}, never {phase:?}", self.phase()));
    }

    fn sent(&self) -> usize {
        self.lms.sent.load(Ordering::SeqCst)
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
        r.served(async |r| r.reaches(Phase::Done).await).await;
        let dir = r.dir.clone();
        assert_eq!(r.kept(1), Some(Kept::Never), "{what}");

        let mut again = rig_in(dir, [file(FLAC)], open());
        again.waves.current(Some(source(1)), true);
        again.served(async |r| r.reaches(Phase::Done).await).await;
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
            r.reaches(Phase::Failed).await;
            let kept = WaveformCache::new(r.dir.path()).get(&source(1).key);
            assert_eq!(kept, None);
            assert!(r.delivered.is_empty());
            r.waves.current(Some(source(1)), true);
            assert_eq!(r.phase(), Phase::Failed, "tried again without a stop");
            r.waves.current(Some(source(1)), false);
            assert_eq!(r.phase(), Phase::Failed, "tried again while stopped");
            r.waves.current(Some(source(1)), true);
            assert_eq!(r.delivered.recv().await.unwrap().0, source(1).key);
        })
        .await;
    }
}

#[tokio::test]
async fn an_analysis_with_a_result_is_not_done_again_for_the_same_track() {
    for reply in [file(FLAC), file(&[7; 100_000])] {
        let mut r = rig([reply], open());
        r.waves.current(Some(source(1)), true);
        r.served(async |r| r.reaches(Phase::Done).await).await;
        r.waves.current(Some(source(1)), false);
        r.waves.current(Some(source(1)), true);
        assert_eq!(r.phase(), Phase::Done, "after a stop");
        r.waves.enable(false);
        r.waves.enable(true);
        assert_eq!(r.phase(), Phase::Done, "after the setting");
    }
}

#[tokio::test]
async fn a_track_change_cuts_the_analysis_and_its_download() {
    let rescanned = Source {
        track: 7,
        ..source(1)
    };
    for next in [source(2), rescanned] {
        let mut r = rig([held(), file(FLAC)], open());
        r.waves.current(Some(source(1)), true);
        r.served(async |r| {
            assert_eq!(r.asked.recv().await.unwrap(), "/music/1/download");
            assert!(r.left.is_empty());
            r.waves.current(Some(next.clone()), true);
            r.left.recv().await.unwrap();
            assert_eq!(r.delivered.recv().await.unwrap().0, next.key);
            let path = format!("/music/{}/download", next.track);
            assert_eq!(r.asked.recv().await.unwrap(), path);
        })
        .await;
        if next.track == 2 {
            assert_eq!(r.kept(1), None);
        }
    }
}

#[tokio::test]
async fn switched_off_nothing_is_read_or_asked() {
    let dir = temp();
    let levels = Waveform::new([9; Waveform::LEVELS]);
    WaveformCache::new(dir.path()).put(&source(1).key, &Kept::Levels(levels.clone()));
    let mut r = rig_off(dir, [file(FLAC)], open());
    r.waves.current(Some(source(2)), true);
    r.served(async |r| {
        a_moment().await;
        assert_eq!(r.phase(), Phase::New, "the cache was read");
        r.waves.current(Some(source(1)), true);
        a_moment().await;
        assert!(r.asked.is_empty() && r.delivered.is_empty());

        r.waves.enable(true);
        let got = r.delivered.recv().await.unwrap();
        assert_eq!(got, (source(1).key, levels), "the levels of the cache");
        assert!(r.asked.is_empty());
        r.waves.current(Some(source(2)), true);
        assert_eq!(r.delivered.recv().await.unwrap().0, source(2).key);
    })
    .await;
}

#[tokio::test]
async fn switching_off_cuts_the_analysis_and_its_download() {
    let mut r = rig([held(), file(FLAC)], open());
    r.waves.current(Some(source(1)), true);
    r.served(async |r| {
        assert_eq!(r.asked.recv().await.unwrap(), "/music/1/download");
        r.waves.enable(false);
        r.left.recv().await.unwrap();
        r.waves.current(Some(source(2)), true);
        a_moment().await;
        assert_eq!(r.phase(), Phase::New);
        assert!(r.asked.is_empty(), "a track change while off");
        r.waves.enable(true);
        assert_eq!(r.delivered.recv().await.unwrap().0, source(2).key);
        assert_eq!(r.asked.recv().await.unwrap(), "/music/2/download");
    })
    .await;
    assert_eq!(r.kept(1), None);
}

#[tokio::test]
async fn switched_on_again_the_current_track_is_analysed_without_a_word_from_lms() {
    let mut r = rig([held(), file(FLAC)], open());
    r.waves.current(Some(source(1)), true);
    r.served(async |r| {
        r.asked.recv().await.unwrap();
        r.waves.enable(false);
        r.waves.enable(true);
        assert_eq!(r.delivered.recv().await.unwrap().0, source(1).key);
        assert_eq!(r.asked.recv().await.unwrap(), "/music/1/download");
    })
    .await;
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
    let mut r = rig([held()], open());
    r.waves.current(Some(source(1)), true);
    r.served(async |r| r.asked.recv().await.unwrap()).await;
    r.reaches(Phase::Failed).await;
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
        let sent = r.sent();
        assert!(sent > 0 && sent < pcm.len() / 2, "{sent} bytes");
        assert!(r.delivered.is_empty());
        calm.store(true, Ordering::SeqCst);
        r.delivered.recv().await.unwrap();
    })
    .await;
}

#[tokio::test]
async fn no_chunk_is_taken_from_the_network_while_the_pipe_is_full() {
    let looks = AtomicUsize::new(0);
    // Open once, for the analysis to start: the decoder never takes a byte.
    let gate = Box::new(move || looks.fetch_add(1, Ordering::SeqCst) == 0);
    let mut r = rig([file(&wav(5))], gate);
    r.waves.current(Some(source(1)), true);
    r.served(async |r| {
        while r.sent() < 3 * CHUNK {
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
        a_moment().await;
        assert_eq!(r.sent(), 3 * CHUNK);
    })
    .await;
}

/// Looks at the thread's own state from the gate: how much waits in the pipe at most, and
/// whether the gate is ever asked under the lock.
#[derive(Default)]
struct Probe {
    waves: OnceLock<Waveforms>,
    most: AtomicUsize,
    under_lock: AtomicBool,
}

impl Probe {
    fn gate(self: &Arc<Self>) -> Gate {
        let probe = self.clone();
        Box::new(move || {
            let Some(waves) = probe.waves.get() else {
                return true;
            };
            // Seen once is enough: more waits would end the test before its assert.
            if probe.under_lock.load(Ordering::SeqCst) {
                return true;
            }
            // The io thread may hold it for an instant.
            let asked = Instant::now();
            while asked.elapsed() < Duration::from_secs(10) {
                if let Ok(state) = waves.shared.state.try_lock() {
                    probe.most.fetch_max(state.pipe.waiting, Ordering::SeqCst);
                    return true;
                }
                std::thread::yield_now();
            }
            probe.under_lock.store(true, Ordering::SeqCst);
            true
        })
    }
}

#[tokio::test]
async fn a_chunk_larger_than_the_pipe_is_cut_and_the_gate_is_asked_without_the_lock() {
    let mut levels = Vec::new();
    for chunk in [CHUNK, 5 * PIPE + 1] {
        let probe = Arc::<Probe>::default();
        let reply = Reply {
            chunk,
            ..file(&wav(5))
        };
        let mut r = rig([reply], probe.gate());
        assert!(probe.waves.set(r.waves.clone()).is_ok());
        r.waves.current(Some(source(1)), true);
        levels.push(r.served(async |r| r.delivered.recv().await.unwrap()).await);
        assert!(!probe.under_lock.load(Ordering::SeqCst));
        let most = probe.most.load(Ordering::SeqCst);
        assert!(most > PIPE / 2 && most <= PIPE, "{most} bytes");
    }
    assert_eq!(levels[0], levels[1]);
}

/// The decoder's side alone, with the worker switched off.
fn reader(r: &Rig) -> PipeReader {
    PipeReader {
        shared: r.waves.shared.clone(),
        turn: r.waves.shared.lock().turn,
        block: Vec::new(),
        at: 0,
    }
}

#[test]
fn the_block_being_read_counts_in_the_pipe() {
    let r = rig_off(temp(), [file(b"")], open());
    let (shared, mut reader) = (&r.waves.shared, reader(&r));
    let waiting = || shared.lock().pipe.waiting;
    shared.push(reader.turn, vec![1; 10]);
    shared.push(reader.turn, vec![2; 5]);
    shared.push(reader.turn + 1, vec![3; 7]);
    assert_eq!(waiting(), 15);
    let mut buf = [0; 6];
    assert_eq!(reader.read(&mut buf).unwrap(), 6);
    assert_eq!((buf, waiting()), ([1; 6], 15));
    assert_eq!(reader.read(&mut buf).unwrap(), 4);
    assert_eq!(waiting(), 15);
    assert_eq!(reader.read(&mut buf).unwrap(), 5);
    assert_eq!((&buf[..5], waiting()), (&[2; 5][..], 5));
    shared.lock().pipe.end = Some(End::Whole);
    assert_eq!(reader.read(&mut buf).unwrap(), 0);
    assert_eq!(waiting(), 0);
}

#[test]
fn the_decoder_reads_nothing_more_of_a_track_that_is_gone() {
    let r = rig_off(temp(), [file(b"")], open());
    let (shared, mut reader) = (&r.waves.shared, reader(&r));
    shared.push(reader.turn, vec![1; 10]);
    let mut buf = [0; 6];
    assert_eq!(reader.read(&mut buf).unwrap(), 6);
    r.waves.current(Some(source(2)), true);
    shared.push(reader.turn + 1, vec![2; 10]);
    let error = reader.read(&mut buf).unwrap_err();
    assert_eq!(error.to_string(), "track changed");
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
        r.reaches(Phase::Done).await;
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
        on: true,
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
    let after = |ms, open| state.step(start + Duration::from_millis(ms), TIMING, open);
    for open in [None, Some(true)] {
        assert_eq!(after(0, open), Step::Pause(Duration::from_secs(5)));
        assert_eq!(after(4999, open), Step::Pause(Duration::from_millis(1)));
    }
    assert_eq!(after(5000, None), Step::AskGate);
    assert_eq!(after(5000, Some(true)), Step::Analyse(source(1).key));
}

#[test]
fn a_closed_gate_is_looked_at_twice_per_second() {
    let start = Instant::now();
    let state = job(Some(start), Phase::Waiting);
    let step = state.step(start + TIMING.delay, TIMING, Some(false));
    assert_eq!(step, Step::Pause(Duration::from_millis(500)));
}

#[test]
fn nothing_to_compute_wakes_nobody() {
    let start = Instant::now();
    let off = |phase| State {
        on: false,
        ..job(Some(start), phase)
    };
    for state in [
        State::default(),
        job(None, Phase::Waiting),
        job(Some(start), Phase::Done),
        job(Some(start), Phase::Failed),
        off(Phase::New),
        off(Phase::Waiting),
    ] {
        assert_eq!(state.step(start + WAIT, TIMING, None), Step::Idle);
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
    r.waves.enable(false);
    r.waves.enable(true);
    assert_eq!(started(), Some(start), "the setting");
    let switched = r.thread.shared.lock().turn;
    assert_eq!(switched, turn + 1);
    r.waves.current_at(Some(source(1)), false, after(4));
    assert_eq!(started(), None);
    r.waves.current_at(Some(source(1)), true, after(9));
    assert_eq!(started(), Some(after(9)));
    assert_eq!(r.thread.shared.lock().turn, switched);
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
    assert!(!calm(1, 100, false));
    assert!(calm(50, 100, false));
    assert!(calm(49, 100, true));
    assert!(!calm(u32::MAX / 2, u32::MAX, false));
}

#[tokio::test]
async fn an_analysis_in_progress_does_not_hold_the_end_of_the_app() {
    let mut r = rig([held()], open());
    r.waves.current(Some(source(1)), true);
    let (waves, lms) = (r.waves.clone(), r.lms.clone());
    let end = async {
        r.asked.recv().await.unwrap();
        drop(r.thread);
        waves.current(Some(source(2)), true);
        waves.enable(false);
        assert!(!waves.has_track());
    };
    let both = async { tokio::join!(waves.serve(&*lms), end) };
    tokio::time::timeout(WAIT, both).await.expect("still there");
    assert!(r.asked.is_empty() && r.delivered.is_empty());
}

#[test]
fn a_detached_thread_is_not_waited_for() {
    let (entered, looked) = mpsc::channel();
    let (release, held) = mpsc::channel::<()>();
    let held = Mutex::new(held);
    let gate = Box::new(move || {
        entered.send(()).unwrap();
        held.lock().unwrap().recv().is_ok()
    });
    let mut r = rig([file(FLAC)], gate);
    r.waves.current(Some(source(1)), true);
    looked.recv_timeout(WAIT).expect("the gate is not asked");
    let thread = r.thread.0.take().unwrap();
    assert!(in_time(move || thread.detach()), "waited for");
    // It ends by itself: what it owns, the gate included, is freed.
    drop((release, r));
    let end = looked.recv_timeout(WAIT);
    assert_eq!(end, Err(mpsc::RecvTimeoutError::Disconnected));
}

/// The thread as the app starts it, with `ui` as the section of the config.
fn assembled(ui: &str, replies: [Reply; 1]) -> (Rig, Arc<Store>, watch::Sender<Option<Ringing>>) {
    let dir = temp();
    let config = crate::tests::config(&format!(
        "version = 1\n[ui]\n{ui}\n[paths]\ndata_dir = {0:?}\ncache_dir = {0:?}\n",
        dir.path()
    ));
    let store = Store::open(&config);
    let (ring, ringing) = watch::channel(None);
    let rig = rig_of(dir, replies, |deliver| {
        let post = move |update| {
            if let UiUpdate::Waveform { key, levels } = update {
                let _ = deliver.send((key, levels));
            }
        };
        start_with(&config, &store, Arc::default(), ringing, post, FAST).unwrap()
    });
    (rig, store, ring)
}

fn a_ring() -> Ringing {
    Ringing {
        id: "a1".to_owned(),
        sound: RingSound::Server,
    }
}

#[tokio::test]
async fn a_ringing_alarm_holds_the_analysis() {
    let (mut r, _store, ring) = assembled("", [file(FLAC)]);
    ring.send_replace(Some(a_ring()));
    r.waves.current(Some(source(1)), true);
    r.served(async |r| {
        r.reaches(Phase::Waiting).await;
        a_moment().await;
        assert!(r.asked.is_empty() && r.delivered.is_empty());
        ring.send_replace(None);
        assert_eq!(r.delivered.recv().await.unwrap().0, source(1).key);
    })
    .await;
    // Ends the worker: it stores what it has delivered.
    drop(r.thread);
    let kept = WaveformCache::new(r.dir.path().join(FOLDER)).get(&source(1).key);
    assert!(kept.is_some(), "in its own folder of the cache");
}

#[tokio::test]
async fn the_setting_of_the_screen_switches_the_analysis() {
    let (mut r, store, _ring) = assembled("waveform = false", [file(FLAC)]);
    r.waves.current(Some(source(1)), true);
    r.served(async |r| {
        a_moment().await;
        assert!(r.asked.is_empty(), "off in the config");
        store.apply(SettingChange::Waveform(true));
        assert_eq!(r.delivered.recv().await.unwrap().0, source(1).key);
        r.asked.recv().await.unwrap();
        store.apply(SettingChange::Waveform(false));
        r.waves.current(Some(source(2)), true);
        a_moment().await;
        assert!(r.asked.is_empty(), "off on the screen");
    })
    .await;
}

#[test]
fn an_alarm_that_rings_closes_the_gate() {
    let (alarm, ringing) = watch::channel(None);
    let gate = gate(Arc::default(), ringing);
    assert!(gate());
    alarm.send_replace(Some(a_ring()));
    assert!(!gate());
    alarm.send_replace(None);
    assert!(gate());
}

#[test]
fn a_late_stream_closes_the_gate() {
    let status = Arc::new(EngineStatus::default());
    status.stream_size.store(100, Relaxed);
    let gate = gate(status.clone(), watch::channel(None).1);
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
