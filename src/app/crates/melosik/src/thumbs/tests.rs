use std::cell::RefCell;
use std::future::Future;
use std::rc::Rc;
use std::sync::mpsc;
use std::time::Duration;

use melosik_lms::TransportError;
use tempfile::TempDir;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

use super::*;
use crate::art::turn::tests::queued;

const WAIT: Duration = Duration::from_secs(10);

fn key(id: &str) -> ThumbKey {
    ThumbKey {
        cover: CoverRef::Artwork(id.into()),
        side: 72,
    }
}

/// Answers a cover with its own path; `missing` is a 404, `held` never answers.
#[derive(Clone, Default)]
struct Server {
    gets: Rc<RefCell<Vec<String>>>,
    /// When each cover was asked, by the paused clock.
    times: Rc<RefCell<Vec<Instant>>>,
    /// The covers with this in their path get this error.
    failing: Rc<RefCell<Option<(&'static str, TransportError)>>>,
}

fn connect() -> TransportError {
    TransportError::Connect("refused".into())
}

impl Server {
    fn asked(&self, id: &str) -> usize {
        let needle = format!("/{id}/");
        self.gets
            .borrow()
            .iter()
            .filter(|p| p.contains(&needle))
            .count()
    }

    fn fail(&self, path: &'static str, error: TransportError) {
        *self.failing.borrow_mut() = Some((path, error));
    }

    fn recover(&self) {
        *self.failing.borrow_mut() = None;
    }

    /// The seconds after `start` at which `id` was asked.
    fn seconds(&self, id: &str, start: Instant) -> Vec<u64> {
        let needle = format!("/{id}/");
        let (gets, times) = (self.gets.borrow(), self.times.borrow());
        gets.iter()
            .zip(times.iter())
            .filter(|(path, _)| path.contains(&needle))
            .map(|(_, at)| (*at - start).as_secs())
            .collect()
    }
}

impl Transport for Server {
    fn post(&self, _: &str, _: Vec<u8>) -> impl Future<Output = Result<Vec<u8>, TransportError>> {
        std::future::pending()
    }

    fn get(&self, path: &str, _: usize) -> impl Future<Output = Result<Vec<u8>, TransportError>> {
        self.gets.borrow_mut().push(path.to_owned());
        self.times.borrow_mut().push(Instant::now());
        let failing = self.failing.borrow().clone();
        let path = path.to_owned();
        async move {
            if let Some((_, error)) = failing.filter(|(failing, _)| path.contains(failing)) {
                return Err(error);
            }
            if path.contains("/held/") {
                std::future::pending::<()>().await;
            }
            if path.contains("/missing/") {
                return Err(TransportError::Status(404));
            }
            Ok(path.into_bytes())
        }
    }
}

struct Rig {
    thread: ThumbThread,
    thumbs: Thumbs,
    /// The key and the side of what was delivered, None for the missing state.
    delivered: UnboundedReceiver<(ThumbKey, Option<u32>)>,
    /// The bytes of each preparation, as it starts.
    started: UnboundedReceiver<String>,
    /// Lets a `slow` preparation end.
    release: mpsc::Sender<()>,
    server: Server,
    cache: CoverCache,
    _dir: TempDir,
}

fn fake_prepare(started: UnboundedSender<String>, release: mpsc::Receiver<()>) -> Prepare {
    Box::new(move |bytes, side| {
        let text = String::from_utf8_lossy(bytes).into_owned();
        let _ = started.send(text.clone());
        if text.contains("slow") {
            let _ = release.recv();
        }
        assert!(!text.contains("panic"), "a decoder bug");
        (!text.contains("undecodable")).then(|| SharedPixelBuffer::new(side, side))
    })
}

fn rig(budget: usize) -> Rig {
    let (deliver, delivered) = unbounded_channel();
    let (started_tx, started) = unbounded_channel();
    let (release, release_rx) = mpsc::channel();
    let thread = ThumbThread::with_budget(
        fake_prepare(started_tx, release_rx),
        Box::new(move |key, thumb: Thumb| {
            let _ = deliver.send((key, thumb.map(|t| t.width())));
        }),
        budget,
    )
    .unwrap();
    let dir = tempfile::tempdir().unwrap();
    Rig {
        thumbs: thread.handle(),
        thread,
        delivered,
        started,
        release,
        server: Server::default(),
        cache: CoverCache::new(dir.path(), 1, |b| !b.windows(4).any(|w| w == b"/bad")),
        _dir: dir,
    }
}

impl Rig {
    async fn serving(&self, body: impl Future<Output = ()>) {
        tokio::select! {
            () = self.thumbs.serve(&self.cache, &self.server) => panic!("serve returned"),
            () = body => {}
        }
    }
}

/// What the worker does is not seen by the paused clock, which would jump to the next retry
/// meanwhile: these waits never leave the runtime idle, so the clock stands still.
async fn next<T>(rx: &mut UnboundedReceiver<T>) -> T {
    let deadline = std::time::Instant::now() + WAIT;
    loop {
        if let Ok(got) = rx.try_recv() {
            return got;
        }
        assert!(std::time::Instant::now() < deadline, "nothing came");
        tokio::task::yield_now().await;
    }
}

async fn until(done: impl Fn() -> bool) {
    let deadline = std::time::Instant::now() + WAIT;
    while !done() {
        assert!(std::time::Instant::now() < deadline, "it never happened");
        tokio::task::yield_now().await;
    }
}

/// The paused clock moves only once nothing is left to do.
async fn elapse(seconds: u64) {
    tokio::time::sleep(Duration::from_secs(seconds)).await;
}

#[tokio::test(start_paused = true)]
async fn wanted_thumbnails_are_fetched_once_and_kept() {
    let mut rig = rig(CACHE_BYTES);
    let big = ThumbKey {
        cover: CoverRef::Artwork("big".into()),
        side: 4000,
    };
    let mut rx = std::mem::replace(&mut rig.delivered, unbounded_channel().1);
    let delivered = RefCell::new(Vec::new());
    rig.serving(async {
        assert!(
            rig.thumbs
                .want([key("a"), key("b"), key("a"), big.clone()])
                .is_empty()
        );
        for _ in 0..3 {
            let got = next(&mut rx).await;
            delivered.borrow_mut().push(got);
        }
        let hits = rig.thumbs.want([key("b"), key("a")]);
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].0, key("b"));
        assert!(
            hits.iter()
                .all(|(_, t)| t.as_ref().is_some_and(|t| t.width() == 72))
        );
    })
    .await;
    assert_eq!(
        delivered.into_inner(),
        [
            (key("a"), Some(72)),
            (key("b"), Some(72)),
            (big, Some(MAX_SIDE))
        ]
    );
    assert_eq!((rig.server.asked("a"), rig.server.asked("b")), (1, 1));
    assert!(rig.server.gets.borrow()[2].contains("512x512"));
}

#[tokio::test(start_paused = true)]
async fn the_thumbnails_of_another_server_are_dropped() {
    let mut rig = rig(CACHE_BYTES);
    let mut rx = std::mem::replace(&mut rig.delivered, unbounded_channel().1);
    rig.serving(async {
        rig.thumbs.want([key("a")]);
        assert_eq!(next(&mut rx).await, (key("a"), Some(72)));
        rig.thumbs.want([key("a"), key("held")]);
        until(|| rig.server.asked("held") == 1).await;
        rig.thumbs.forget();
        rig.cache.belong_to("other:9000").await.unwrap();
        assert!(rig.thumbs.want([key("a")]).is_empty());
        assert_eq!(next(&mut rx).await, (key("a"), Some(72)));
    })
    .await;
    assert_eq!((rig.server.asked("a"), rig.server.asked("held")), (2, 1));
    assert!(rx.try_recv().is_err());
}

#[tokio::test(start_paused = true)]
async fn a_fetch_no_longer_wanted_is_dropped() {
    let mut rig = rig(CACHE_BYTES);
    let mut rx = std::mem::replace(&mut rig.delivered, unbounded_channel().1);
    rig.serving(async {
        rig.thumbs.want([key("held")]);
        until(|| rig.server.asked("held") == 1).await;
        // Still wanted: the fetch goes on.
        rig.thumbs.want([key("held"), key("a")]);
        elapse(1).await;
        assert_eq!(rig.server.asked("a"), 0);
        rig.thumbs.want([key("a")]);
        assert_eq!(next(&mut rx).await, (key("a"), Some(72)));
    })
    .await;
    assert_eq!(rig.server.asked("held"), 1);
    assert!(rx.try_recv().is_err());
}

#[tokio::test(start_paused = true)]
async fn a_request_cancelled_before_its_fetch_is_never_asked() {
    let mut rig = rig(CACHE_BYTES);
    let mut rx = std::mem::replace(&mut rig.delivered, unbounded_channel().1);
    rig.serving(async {
        rig.thumbs.want([key("held"), key("a"), key("b")]);
        until(|| rig.server.asked("held") == 1).await;
        rig.thumbs.want([key("b")]);
        assert_eq!(next(&mut rx).await, (key("b"), Some(72)));
        elapse(1).await;
    })
    .await;
    assert_eq!(rig.server.asked("a"), 0);
    assert!(rx.try_recv().is_err());
}

#[tokio::test(start_paused = true)]
async fn a_failure_that_may_pass_is_asked_again_with_a_growing_delay() {
    for error in [
        connect(),
        TransportError::NoNetwork("no route".into()),
        TransportError::Timeout,
        TransportError::Empty,
        TransportError::Http("end of file before message length reached".into()),
    ] {
        let mut rig = rig(CACHE_BYTES);
        let mut rx = std::mem::replace(&mut rig.delivered, unbounded_channel().1);
        let start = Instant::now();
        rig.serving(async {
            rig.server.fail("/", error.clone());
            rig.thumbs.want([key("a")]);
            elapse(200).await;
            assert_eq!(
                rig.server.seconds("a", start),
                [0, 5, 15, 35, 75, 135, 195],
                "{error}"
            );
            // The missing state is delivered once, not at each try.
            assert_eq!(next(&mut rx).await, (key("a"), None));
            assert!(rx.try_recv().is_err());
            rig.server.recover();
            until(|| rig.server.asked("a") == 7).await;
            tokio::time::sleep_until(start + Duration::from_secs(255)).await;
            assert_eq!(next(&mut rx).await, (key("a"), Some(72)));
            assert_eq!(rig.server.asked("a"), 8);
            // A success goes back to the first delay.
            rig.server.fail("/", error.clone());
            rig.thumbs.want([key("b")]);
            elapse(6).await;
            assert_eq!(rig.server.seconds("b", start), [255, 260], "{error}");
        })
        .await;
    }
}

#[tokio::test(start_paused = true)]
async fn a_server_down_gets_one_request_per_deadline_for_all_the_thumbnails() {
    let mut rig = rig(CACHE_BYTES);
    let mut rx = std::mem::replace(&mut rig.delivered, unbounded_channel().1);
    let keys: Vec<_> = (0..60).map(|n| key(&format!("n{n}"))).collect();
    let start = Instant::now();
    rig.serving(async {
        rig.server.fail("/", connect());
        rig.thumbs.want(keys.clone());
        elapse(70).await;
        let asked: Vec<_> = rig
            .server
            .times
            .borrow()
            .iter()
            .map(|at| (*at - start).as_secs())
            .collect();
        assert_eq!(asked, [0, 5, 15, 35]);
        rig.server.recover();
        elapse(5).await;
        let mut shown = HashSet::new();
        while shown.len() < keys.len() {
            if let (key, Some(_)) = next(&mut rx).await {
                assert!(shown.insert(key));
            }
        }
        assert_eq!(rig.server.gets.borrow().len(), 4 + keys.len());
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn a_scroll_during_the_delay_fetches_at_once_from_a_server_that_answers() {
    let mut rig = rig(CACHE_BYTES);
    let mut rx = std::mem::replace(&mut rig.delivered, unbounded_channel().1);
    let start = Instant::now();
    rig.serving(async {
        rig.server.fail("/broken/", TransportError::Status(503));
        rig.thumbs.want([key("broken")]);
        assert_eq!(next(&mut rx).await, (key("broken"), None));
        elapse(6).await;
        rig.thumbs.want([key("broken"), key("a")]);
        assert_eq!(next(&mut rx).await, (key("a"), Some(72)));
        elapse(6).await;
    })
    .await;
    assert_eq!(rig.server.seconds("a", start), [6]);
    // The success at 6 s brings the try of 15 s back to 5 s later.
    assert_eq!(rig.server.seconds("broken", start), [0, 5, 11]);
}

#[tokio::test(start_paused = true)]
async fn a_cover_the_server_refuses_three_times_waits_until_wanted_anew() {
    for status in [500, 599] {
        let mut rig = rig(CACHE_BYTES);
        let mut rx = std::mem::replace(&mut rig.delivered, unbounded_channel().1);
        let start = Instant::now();
        rig.serving(async {
            rig.server.fail("/", TransportError::Status(status));
            rig.thumbs.want([key("a")]);
            elapse(200).await;
            assert_eq!(rig.server.seconds("a", start), [0, 5, 15], "{status}");
            assert_eq!(next(&mut rx).await, (key("a"), None));
            assert!(rx.try_recv().is_err());
            // Still shown: asking for it again changes nothing.
            rig.thumbs.want([key("a")]);
            elapse(100).await;
            assert_eq!(rig.server.asked("a"), 3);
            rig.thumbs.want([]);
            rig.thumbs.want([key("a")]);
            elapse(200).await;
            assert_eq!(rig.server.asked("a"), 6, "{status}");
        })
        .await;
    }
}

#[tokio::test(start_paused = true)]
async fn only_refusals_in_a_row_stop_a_cover() {
    let rig = rig(CACHE_BYTES);
    let start = Instant::now();
    rig.serving(async {
        rig.server.fail("/", TransportError::Status(503));
        rig.thumbs.want([key("a")]);
        elapse(6).await;
        rig.server.fail("/", TransportError::Timeout);
        elapse(10).await;
        rig.server.fail("/", TransportError::Status(503));
        elapse(200).await;
    })
    .await;
    assert_eq!(rig.server.seconds("a", start), [0, 5, 15, 35, 75, 135]);
}

#[tokio::test(start_paused = true)]
async fn a_scroll_waits_for_the_deadline_while_the_server_is_silent() {
    for error in [
        connect(),
        TransportError::NoNetwork("no route".into()),
        TransportError::Timeout,
    ] {
        let mut rig = rig(CACHE_BYTES);
        let mut rx = std::mem::replace(&mut rig.delivered, unbounded_channel().1);
        let start = Instant::now();
        rig.serving(async {
            rig.server.fail("/", error.clone());
            rig.thumbs.want([key("a")]);
            assert_eq!(next(&mut rx).await, (key("a"), None));
            rig.server.recover();
            elapse(1).await;
            rig.thumbs.want([key("b")]);
            elapse(4).await;
            assert_eq!(next(&mut rx).await, (key("b"), Some(72)));
        })
        .await;
        assert_eq!(rig.server.seconds("a", start), [0], "{error}");
        assert_eq!(rig.server.seconds("b", start), [5], "{error}");
    }
}

#[tokio::test(start_paused = true)]
async fn a_cover_of_the_disk_is_shown_while_the_server_is_silent() {
    let mut rig = rig(CACHE_BYTES);
    let mut rx = std::mem::replace(&mut rig.delivered, unbounded_channel().1);
    let kept = key("kept");
    let fetched = rig.cache.fetch(&rig.server, &kept.cover, kept.side()).await;
    assert!(fetched.is_ok());
    let start = Instant::now();
    rig.serving(async {
        rig.server.fail("/", connect());
        rig.thumbs.want([key("a")]);
        assert_eq!(next(&mut rx).await, (key("a"), None));
        rig.thumbs.want([key("a"), key("b"), kept.clone()]);
        // The clock stands still here: this comes before the end of the delay.
        assert_eq!(next(&mut rx).await, (kept.clone(), Some(72)));
        elapse(16).await;
    })
    .await;
    assert_eq!(rig.server.asked("kept"), 1, "the fetch before the silence");
    // The delays go on as if the disk had not been read.
    assert_eq!(rig.server.seconds("b", start), [5]);
    assert_eq!(rig.server.seconds("a", start), [0, 15]);
}

#[tokio::test(start_paused = true)]
async fn a_scroll_that_drops_the_try_of_a_silent_server_waits_again() {
    let rig = rig(CACHE_BYTES);
    let start = Instant::now();
    rig.serving(async {
        rig.server.fail("/a/", TransportError::Timeout);
        rig.thumbs.want([key("a")]);
        elapse(1).await;
        rig.thumbs.want([key("held")]);
        elapse(5).await;
        rig.thumbs.want([key("b")]);
        elapse(6).await;
    })
    .await;
    assert_eq!(rig.server.seconds("held", start), [5]);
    assert_eq!(rig.server.seconds("b", start), [11]);
}

#[tokio::test(start_paused = true)]
async fn a_dropped_try_waits_the_current_delay_without_lengthening_it() {
    let rig = rig(CACHE_BYTES);
    let start = Instant::now();
    rig.serving(async {
        rig.server.fail("/a/", TransportError::Timeout);
        rig.thumbs.want([key("a")]);
        elapse(6).await;
        rig.thumbs.want([key("held")]);
        elapse(10).await;
        rig.thumbs.want([key("b")]);
        elapse(11).await;
    })
    .await;
    assert_eq!(rig.server.seconds("held", start), [15]);
    assert_eq!(rig.server.seconds("b", start), [26]);
}

#[tokio::test(start_paused = true)]
async fn a_server_answering_errors_is_asked_each_thumbnail_once_then_one_per_deadline() {
    let rig = rig(CACHE_BYTES);
    let start = Instant::now();
    rig.serving(async {
        rig.server.fail("/", TransportError::Status(503));
        rig.thumbs.want((0..60).map(|n| key(&format!("n{n}"))));
        elapse(70).await;
    })
    .await;
    let asked: Vec<_> = rig
        .server
        .times
        .borrow()
        .iter()
        .map(|at| (*at - start).as_secs())
        .collect();
    let mut expected = vec![0; 60];
    expected.extend([5, 15, 35]);
    assert_eq!(asked, expected);
}

#[tokio::test(start_paused = true)]
async fn a_cover_that_always_fails_does_not_hold_the_others_up() {
    for (error, a, b) in [
        (TransportError::Status(503), vec![0, 5, 35], vec![0, 15]),
        (TransportError::Timeout, vec![0, 15], vec![5, 35]),
    ] {
        let rig = rig(CACHE_BYTES);
        let start = Instant::now();
        rig.serving(async {
            rig.server.fail("/", error.clone());
            rig.thumbs.want([key("a"), key("b")]);
            elapse(36).await;
        })
        .await;
        assert_eq!(rig.server.seconds("a", start), a, "{error}");
        assert_eq!(rig.server.seconds("b", start), b, "{error}");
    }
}

#[tokio::test(start_paused = true)]
async fn a_new_session_asks_at_once() {
    let rig = rig(CACHE_BYTES);
    let start = Instant::now();
    rig.server.fail("/", connect());
    rig.thumbs.want([key("a")]);
    rig.serving(elapse(1)).await;
    rig.serving(elapse(1)).await;
    assert_eq!(rig.server.seconds("a", start), [0, 1]);
}

#[derive(Default)]
struct Wakes(std::sync::atomic::AtomicUsize);

impl std::task::Wake for Wakes {
    fn wake(self: Arc<Self>) {
        self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    }
}

#[tokio::test(start_paused = true)]
async fn nothing_wakes_the_core_once_nothing_is_wanted() {
    for (wanted, wakes) in [(vec![key("a")], 1), (vec![], 0)] {
        let rig = rig(CACHE_BYTES);
        rig.server.fail("/", connect());
        rig.thumbs.want([key("a")]);
        let mut serve = std::pin::pin!(rig.thumbs.serve(&rig.cache, &rig.server));
        tokio::select! {
            () = &mut serve => panic!("serve returned"),
            () = elapse(1) => {}
        }
        rig.thumbs.want(wanted);
        let count = Arc::new(Wakes::default());
        let waker = std::task::Waker::from(count.clone());
        let mut context = std::task::Context::from_waker(&waker);
        assert!(serve.as_mut().poll(&mut context).is_pending());
        // The change of what is wanted may itself have woken it once.
        assert!(serve.as_mut().poll(&mut context).is_pending());
        let before = count.0.load(std::sync::atomic::Ordering::SeqCst);
        tokio::time::advance(Duration::from_secs(3600)).await;
        let after = count.0.load(std::sync::atomic::Ordering::SeqCst);
        assert_eq!(after - before, wakes);
        assert_eq!(rig.server.asked("a"), 1);
    }
}

#[tokio::test(start_paused = true)]
async fn a_preparation_no_longer_wanted_is_neither_delivered_nor_kept() {
    let mut rig = rig(CACHE_BYTES);
    let mut rx = std::mem::replace(&mut rig.delivered, unbounded_channel().1);
    let mut started = std::mem::replace(&mut rig.started, unbounded_channel().1);
    rig.serving(async {
        rig.thumbs.want([key("slow"), key("a")]);
        assert!(next(&mut started).await.contains("/slow/"));
        until(|| rig.thumbs.shared.lock().fetched.is_some()).await;
        // The fetched cover waiting for the worker goes with its key.
        rig.thumbs.want([key("b")]);
        assert!(rig.thumbs.shared.lock().fetched.is_none());
        rig.release.send(()).unwrap();
        assert_eq!(next(&mut rx).await, (key("b"), Some(72)));
        assert!(rig.thumbs.want([key("slow")]).is_empty());
        rig.release.send(()).unwrap();
        assert_eq!(next(&mut rx).await, (key("slow"), Some(72)));
    })
    .await;
    assert!(rx.try_recv().is_err());
}

#[tokio::test(start_paused = true)]
async fn a_cover_not_fetched_is_missing_and_asked_again_only_when_wanted_anew() {
    let mut rig = rig(CACHE_BYTES);
    let mut rx = std::mem::replace(&mut rig.delivered, unbounded_channel().1);
    rig.serving(async {
        rig.thumbs.want([key("missing")]);
        assert_eq!(next(&mut rx).await, (key("missing"), None));
        assert!(rig.thumbs.want([key("missing"), key("a")]).is_empty());
        assert_eq!(next(&mut rx).await, (key("a"), Some(72)));
        elapse(3600).await;
        assert_eq!(rig.server.asked("missing"), 1);
        rig.thumbs.want([]);
        rig.thumbs.want([key("missing")]);
        assert_eq!(next(&mut rx).await, (key("missing"), None));
        assert_eq!(rig.server.asked("missing"), 2);
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn a_cover_that_cannot_be_decoded_stays_missing() {
    let mut rig = rig(CACHE_BYTES);
    let mut rx = std::mem::replace(&mut rig.delivered, unbounded_channel().1);
    let keys = [key("bad"), key("undecodable"), key("panic"), key("a")];
    rig.serving(async {
        rig.thumbs.want(keys.clone());
        let mut got = Vec::new();
        for _ in 0..4 {
            got.push(next(&mut rx).await);
        }
        got.sort_by_key(|(k, _)| keys.iter().position(|w| w == k));
        assert_eq!(
            got,
            [
                (key("bad"), None),
                (key("undecodable"), None),
                (key("panic"), None),
                (key("a"), Some(72)),
            ]
        );
        // Kept as missing: neither fetched nor prepared again.
        let hits = rig.thumbs.want(keys.clone());
        assert_eq!(hits.len(), 4);
        assert!(hits[..3].iter().all(|(_, t)| t.is_none()));
    })
    .await;
    assert_eq!(rig.server.asked("bad"), 1);
}

#[test]
fn the_wanted_keys_must_fit_the_cache() {
    let rig = rig(2 * key("a").cost_bound());
    rig.thumbs.want([key("a"), key("a"), key("b"), key("c")]);
    assert_eq!(rig.thumbs.shared.lock().wanted, [key("a"), key("b")]);
    let wide = ThumbKey {
        cover: CoverRef::Remote("http://a".into()),
        side: 0,
    };
    assert_eq!(wide.side(), 1);
    assert_eq!(wide.cost_bound(), ENTRY_OVERHEAD + 2 * 8 + 3);
}

#[test]
fn the_screen_asks_each_cover_at_its_side_the_first_one_first() {
    use melosik_ui::browse_screen::Thumbnails;
    let rig = rig(CACHE_BYTES);
    let cover = |id: &str| CoverRef::Artwork(id.into());
    let head = ThumbKey {
        side: 160,
        ..key("a")
    };
    rig.thumbs.shared.lock().keep(key("a"), None);
    rig.thumbs.shared.lock().keep(head.clone(), None);
    let covers = vec![(cover("a"), 160), (cover("a"), 72), (cover("b"), 72)];
    let hits = Thumbnails::want(&rig.thumbs, covers);
    let hits: Vec<_> = hits
        .into_iter()
        .map(|(c, side, t)| (c, side, t.is_some()))
        .collect();
    assert_eq!(hits, [(cover("a"), 160, false), (cover("a"), 72, false)]);
    assert_eq!(rig.thumbs.shared.lock().wanted, [head, key("a"), key("b")]);
}

#[tokio::test(start_paused = true)]
async fn a_closed_thread_serves_and_keeps_nothing() {
    let rig = rig(CACHE_BYTES);
    rig.thumbs.shared.lock().keep(key("a"), None);
    let Rig {
        thread,
        thumbs,
        server,
        cache,
        ..
    } = rig;
    drop(thread);
    assert!(thumbs.want([key("a")]).is_empty());
    tokio::time::timeout(WAIT, thumbs.serve(&cache, &server))
        .await
        .unwrap();
    assert!(!thumbs.shared.lock().kept.contains(&key("a")));
    assert!(server.gets.borrow().is_empty());
}

#[test]
fn the_oldest_thumbnail_not_wanted_goes_first() {
    let thumb = || Some(SharedPixelBuffer::new(72, 72));
    let one = cost(&key("a"), &thumb());
    let mut lru = Lru::new(3 * one);
    for id in ["a", "b", "c"] {
        lru.insert(key(id), thumb(), &HashSet::new());
    }
    lru.insert(key("c"), thumb(), &HashSet::new());
    assert_eq!(lru.bytes, 3 * one);
    assert!(lru.get(&key("a")).is_some());
    lru.insert(key("d"), thumb(), &HashSet::from([key("b")]));
    let kept: Vec<bool> = ["a", "b", "c", "d"]
        .iter()
        .map(|id| lru.contains(&key(id)))
        .collect();
    assert_eq!(kept, [true, true, false, true]);
    assert_eq!(lru.bytes, 3 * one);
    assert!(lru.get(&key("c")).is_none());
    lru.insert(key("e"), None, &HashSet::new());
    assert!(!lru.contains(&key("b")));
    assert_eq!(lru.bytes, 2 * one + cost(&key("e"), &None));
}

#[test]
fn a_real_thumbnail_is_squared_at_its_side() {
    let mut png = Vec::new();
    image::RgbImage::from_pixel(40, 30, image::Rgb([9, 8, 7]))
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .unwrap();
    let thumb = prepare(&png, 72).unwrap();
    assert_eq!((thumb.width(), thumb.height()), (72, 72));
    assert_eq!(thumb.as_slice()[0], Rgb8Pixel { r: 9, g: 8, b: 7 });
    assert!(prepare(b"not an image", 72).is_none());
}

#[test]
fn a_thumbnail_and_a_cover_wait_for_the_same_turn() {
    let turn = art::TURN.take(Rank::Cover);
    let sides = melosik_ui::CoverSides {
        cover: 8,
        card: 8,
        tile: 8,
        viewport: 8,
    };
    let (done, finished) = mpsc::channel();
    std::thread::scope(|scope| {
        let thumbnail = done.clone();
        scope.spawn(move || {
            let _ = prepare(b"not an image", 72);
            thumbnail.send(()).unwrap();
        });
        scope.spawn(move || {
            let _ = art::prepare(b"not an image", sides, Rank::Cover, &|| true);
            done.send(()).unwrap();
        });
        queued(&art::TURN, Rank::Thumbnail, 1);
        queued(&art::TURN, Rank::Cover, 1);
        assert!(finished.try_recv().is_err());
        drop(turn);
    });
    assert_eq!(finished.iter().count(), 2);
}
