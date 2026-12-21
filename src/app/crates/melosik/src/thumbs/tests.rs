use std::cell::RefCell;
use std::future::Future;
use std::rc::Rc;
use std::sync::mpsc;
use std::time::Duration;

use melosik_lms::TransportError;
use tempfile::TempDir;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

use super::*;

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
}

impl Transport for Server {
    fn post(&self, _: &str, _: Vec<u8>) -> impl Future<Output = Result<Vec<u8>, TransportError>> {
        std::future::pending()
    }

    fn get(&self, path: &str, _: usize) -> impl Future<Output = Result<Vec<u8>, TransportError>> {
        self.gets.borrow_mut().push(path.to_owned());
        let path = path.to_owned();
        async move {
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

async fn next(rx: &mut UnboundedReceiver<(ThumbKey, Option<u32>)>) -> (ThumbKey, Option<u32>) {
    tokio::time::timeout(WAIT, rx.recv())
        .await
        .unwrap()
        .unwrap()
}

async fn until(done: impl Fn() -> bool) {
    tokio::time::timeout(WAIT, async {
        while !done() {
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
    })
    .await
    .unwrap();
}

#[tokio::test]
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

#[tokio::test]
async fn a_fetch_no_longer_wanted_is_dropped() {
    let mut rig = rig(CACHE_BYTES);
    let mut rx = std::mem::replace(&mut rig.delivered, unbounded_channel().1);
    rig.serving(async {
        rig.thumbs.want([key("held")]);
        until(|| rig.server.asked("held") == 1).await;
        // Still wanted: the fetch goes on.
        rig.thumbs.want([key("held"), key("a")]);
        tokio::time::sleep(Duration::from_millis(20)).await;
        assert_eq!(rig.server.asked("a"), 0);
        rig.thumbs.want([key("a")]);
        assert_eq!(next(&mut rx).await, (key("a"), Some(72)));
    })
    .await;
    assert!(rx.try_recv().is_err());
}

#[tokio::test]
async fn a_preparation_no_longer_wanted_is_neither_delivered_nor_kept() {
    let mut rig = rig(CACHE_BYTES);
    let mut rx = std::mem::replace(&mut rig.delivered, unbounded_channel().1);
    let mut started = std::mem::replace(&mut rig.started, unbounded_channel().1);
    rig.serving(async {
        rig.thumbs.want([key("slow"), key("a")]);
        let first = tokio::time::timeout(WAIT, started.recv()).await.unwrap();
        assert!(first.unwrap().contains("/slow/"));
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

#[tokio::test]
async fn a_cover_not_fetched_is_missing_and_asked_again_only_when_wanted_anew() {
    let mut rig = rig(CACHE_BYTES);
    let mut rx = std::mem::replace(&mut rig.delivered, unbounded_channel().1);
    rig.serving(async {
        rig.thumbs.want([key("missing")]);
        assert_eq!(next(&mut rx).await, (key("missing"), None));
        assert!(rig.thumbs.want([key("missing"), key("a")]).is_empty());
        assert_eq!(next(&mut rx).await, (key("a"), Some(72)));
        assert_eq!(rig.server.asked("missing"), 1);
        rig.thumbs.want([]);
        rig.thumbs.want([key("missing")]);
        assert_eq!(next(&mut rx).await, (key("missing"), None));
        assert_eq!(rig.server.asked("missing"), 2);
    })
    .await;
}

#[tokio::test]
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
fn the_screen_asks_its_covers_at_one_side() {
    use melosik_ui::browse_screen::Thumbnails;
    let rig = rig(CACHE_BYTES);
    rig.thumbs.shared.lock().keep(key("a"), None);
    let covers = vec![CoverRef::Artwork("a".into()), CoverRef::Artwork("b".into())];
    let hits = Thumbnails::want(&rig.thumbs, covers, 72);
    let hits: Vec<_> = hits.into_iter().map(|(c, t)| (c, t.is_some())).collect();
    assert_eq!(hits, [(CoverRef::Artwork("a".into()), false)]);
    assert_eq!(rig.thumbs.shared.lock().wanted, [key("a"), key("b")]);
}

#[tokio::test]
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
fn a_thumbnail_waits_for_the_cover_being_prepared() {
    let turn = art::preparing();
    let (done, finished) = mpsc::channel();
    let worker = std::thread::spawn(move || {
        let _ = prepare(b"not an image", 72);
        done.send(()).unwrap();
    });
    assert!(finished.recv_timeout(Duration::from_millis(50)).is_err());
    drop(turn);
    finished.recv_timeout(WAIT).unwrap();
    worker.join().unwrap();
}
