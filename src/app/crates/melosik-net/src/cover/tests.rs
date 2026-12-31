use std::cell::RefCell;
use std::future::{Future, ready};
use std::os::fd::AsRawFd;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, SystemTime};

use tokio::sync::Semaphore;

use super::*;
use crate::folder::{RESERVE, Space};

#[derive(Default)]
struct Covers {
    asked: RefCell<Vec<String>>,
    reply: Option<Vec<u8>>,
    on_get: Option<fn()>,
}

impl Transport for Covers {
    fn post(
        &self,
        _path: &str,
        _body: Vec<u8>,
    ) -> impl Future<Output = Result<Vec<u8>, TransportError>> {
        ready(Err(TransportError::Status(405)))
    }

    fn get(
        &self,
        path: &str,
        limit: usize,
    ) -> impl Future<Output = Result<Vec<u8>, TransportError>> {
        self.asked.borrow_mut().push(path.to_owned());
        if let Some(on_get) = self.on_get {
            on_get();
        }
        ready(match &self.reply {
            Some(bytes) if bytes.len() > limit => Err(TransportError::TooLarge(limit)),
            Some(bytes) => Ok(bytes.clone()),
            None => Err(TransportError::Status(404)),
        })
    }
}

fn replying(bytes: &[u8]) -> Covers {
    Covers {
        reply: Some(bytes.to_vec()),
        ..Default::default()
    }
}

/// Stands for the image check: a cover here is any bytes starting with `img`.
fn img(bytes: &[u8]) -> bool {
    bytes.starts_with(b"img")
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("melosik-cover-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

fn aged(path: &Path, secs: u64) {
    let at = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000 + secs);
    std::fs::File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(at)
        .unwrap();
}

#[tokio::test]
async fn covers_are_fetched_once_then_read_from_the_cache() {
    let dir = temp_dir("hit");
    let cache = CoverCache::new(&dir, 32, img);
    let t = replying(b"img jpeg");
    let cover = CoverRef::Artwork("8a2c".into());
    assert_eq!(cache.fetch(&t, &cover, 300).await.unwrap(), b"img jpeg");
    assert_eq!(cache.fetch(&t, &cover, 300).await.unwrap(), b"img jpeg");
    assert_eq!(*t.asked.borrow(), ["/music/8a2c/cover_300x300_m"]);
    assert_eq!(names(&dir), [cover_cache_key(&cover, 300)]);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[tokio::test]
async fn a_cover_is_on_the_disk_only_at_the_size_fetched() {
    let dir = temp_dir("on-disk");
    let cache = CoverCache::new(&dir, 64, img);
    let cover = CoverRef::Artwork("0dd3bd2a".into());
    assert_eq!(cache.on_disk(&cover, 72).await, None);
    cache.fetch(&replying(b"img"), &cover, 72).await.unwrap();
    assert_eq!(
        cache.on_disk(&cover, 72).await.as_deref(),
        Some(&b"img"[..])
    );
    assert_eq!(cache.on_disk(&cover, 208).await, None);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[tokio::test]
async fn missing_empty_large_or_unreadable_covers_are_errors_and_not_cached() {
    let dir = temp_dir("miss");
    let cache = CoverCache::new(&dir, 32, img);
    let cover = CoverRef::Remote("http://x/y.png".into());
    let missing = Covers::default();
    assert!(matches!(
        cache.fetch(&missing, &cover, 64).await,
        Err(CoverError::Transport(TransportError::Status(404)))
    ));
    assert!(matches!(
        cache.fetch(&replying(b""), &cover, 64).await,
        Err(CoverError::Transport(TransportError::Empty))
    ));
    let mut large = b"img".to_vec();
    large.resize(MAX_ENCODED + 1, 0);
    assert!(matches!(
        cache.fetch(&replying(&large), &cover, 64).await,
        Err(CoverError::TooLarge(n)) if n == MAX_ENCODED
    ));
    large.truncate(MAX_ENCODED);
    assert_eq!(
        cache
            .fetch(&replying(&large), &cover, 64)
            .await
            .unwrap()
            .len(),
        MAX_ENCODED
    );
    std::fs::remove_dir_all(&dir).unwrap();
    assert!(matches!(
        cache.fetch(&replying(b"html"), &cover, 64).await,
        Err(CoverError::Unreadable)
    ));
    assert!(!dir.exists());
    assert!(matches!(
        missing.post("/", Vec::new()).await,
        Err(TransportError::Status(405))
    ));
}

#[tokio::test]
async fn an_empty_or_undecodable_entry_is_fetched_again() {
    let dir = temp_dir("bad");
    let cache = CoverCache::new(&dir, 32, img);
    let cover = CoverRef::Artwork("8a2c".into());
    let path = dir.join(cover_cache_key(&cover, 300));
    std::fs::create_dir_all(&dir).unwrap();
    for stale in [&b""[..], b"garbage"] {
        std::fs::write(&path, stale).unwrap();
        let t = replying(b"img jpeg");
        assert_eq!(cache.fetch(&t, &cover, 300).await.unwrap(), b"img jpeg");
        assert_eq!(t.asked.borrow().len(), 1);
        assert_eq!(std::fs::read(&path).unwrap(), b"img jpeg");
    }
    // Removed even when the server has nothing better to give.
    std::fs::write(&path, b"garbage").unwrap();
    assert!(cache.fetch(&Covers::default(), &cover, 300).await.is_err());
    assert!(!path.exists());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[tokio::test]
async fn a_broken_cache_does_not_hide_a_cover() {
    let file = temp_dir("file");
    std::fs::write(&file, b"x").unwrap();
    let t = replying(b"img png");
    let cache = CoverCache::new(&file, 32, img);
    let cover = CoverRef::Server("a.png".into());
    assert_eq!(cache.fetch(&t, &cover, 32).await.unwrap(), b"img png");
    assert!(cache.clean().await.is_err());
    std::fs::remove_file(&file).unwrap();
}

#[tokio::test]
async fn a_failed_write_leaves_no_part() {
    let dir = temp_dir("ro");
    let cover = CoverRef::Artwork("8a2c".into());
    // The entry's name is taken by a folder: the rename fails.
    std::fs::create_dir_all(dir.join(cover_cache_key(&cover, 300)).join("x")).unwrap();
    let cache = CoverCache::new(&dir, 32, img);
    let shown = cache.fetch(&replying(b"img"), &cover, 300).await.unwrap();
    assert_eq!(shown, b"img");
    assert_eq!(names(&dir), [cover_cache_key(&cover, 300)], "no .part left");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[tokio::test]
async fn the_cache_keeps_to_its_bound_oldest_first() {
    let dir = temp_dir("bound");
    std::fs::create_dir_all(&dir).unwrap();
    let half = vec![b'i'; 512 << 10];
    for (name, age) in [("d.img", 1), ("c.img", 2), ("b.img", 3), ("a.img", 4)] {
        std::fs::write(dir.join(name), &half).unwrap();
        aged(&dir.join(name), age);
    }
    std::fs::write(dir.join("x.img.12.0.part"), b"half").unwrap();
    let cache = CoverCache::new(&dir, 2, img);
    cache.clean().await.unwrap();
    assert_eq!(names(&dir), ["a.img", "b.img", "c.img", "d.img"]);

    let cover = CoverRef::Artwork("8a2c".into());
    let t = img_of(512 << 10);
    cache.fetch(&t, &cover, 300).await.unwrap();
    assert_eq!(
        names(&dir),
        [cover_cache_key(&cover, 300), "a.img".into(), "b.img".into()]
    );

    // A cover over the whole bound is kept until the next one replaces it.
    let tiny = CoverCache::new(&dir, 0, img);
    tiny.fetch(&replying(b"img"), &cover, 64).await.unwrap();
    assert_eq!(names(&dir), [cover_cache_key(&cover, 64)]);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[tokio::test]
async fn the_covers_of_another_server_are_dropped_across_a_restart() {
    let dir = temp_dir("server");
    let cover = CoverRef::Artwork("8a2c".into());
    let name = cover_cache_key(&cover, 300);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(&name), "img of no known server").unwrap();
    let cache = CoverCache::new(&dir, 32, img);
    cache.belong_to("a:9000").await.unwrap();
    assert_eq!(names(&dir), [".server"]);
    cache.fetch(&replying(b"img"), &cover, 300).await.unwrap();

    let same = CoverCache::new(&dir, 32, img);
    same.clean().await.unwrap();
    same.belong_to("a:9000").await.unwrap();
    assert_eq!(names(&dir), [".server", name.as_str()]);

    let next = CoverCache::new(&dir, 32, img);
    next.clean().await.unwrap();
    next.belong_to("b:9000").await.unwrap();
    assert_eq!(names(&dir), [".server"]);
    let other = next.fetch(&replying(b"img other"), &cover, 300).await;
    assert_eq!(other.unwrap(), b"img other");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[tokio::test]
async fn the_name_of_the_server_is_never_evicted() {
    let dir = temp_dir("owner");
    let cache = CoverCache::new(&dir, 0, img);
    cache.belong_to("a:9000").await.unwrap();
    aged(&dir.join(".server"), 1);
    cache.clean().await.unwrap();
    let cover = CoverRef::Artwork("8a2c".into());
    cache.fetch(&replying(b"img"), &cover, 64).await.unwrap();
    assert_eq!(names(&dir), [".server", &cover_cache_key(&cover, 64)]);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[tokio::test]
async fn a_server_is_not_named_over_the_covers_of_another() {
    let dir = temp_dir("covers-left");
    CoverCache::new(&dir, 32, img)
        .belong_to("a:9000")
        .await
        .unwrap();
    std::fs::write(dir.join("old.img"), "img").unwrap();
    let covers_stay = Disk {
        remove: |path| {
            if path.extension().is_some() {
                return Err(io::Error::from(io::ErrorKind::PermissionDenied));
            }
            remove(path)
        },
        ..Disk::SYSTEM
    };
    let stuck = CoverCache::on(covers_stay, &dir, 32, img);
    assert!(stuck.belong_to("b:9000").await.is_err());
    assert_eq!(names(&dir), ["old.img"]);

    let unsynced = Disk {
        sync_file: |_| Err(io::Error::from(io::ErrorKind::StorageFull)),
        ..Disk::SYSTEM
    };
    let unsynced = CoverCache::on(unsynced, &dir, 32, img);
    assert!(unsynced.belong_to("b:9000").await.is_err());
    assert!(names(&dir).is_empty());
    std::fs::remove_dir_all(&dir).unwrap();
}

static WRITING: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(0);
static SYNC_GATE: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn gated_sync(file: &std::fs::File) -> io::Result<()> {
    WRITING.add_permits(1);
    drop(SYNC_GATE.lock());
    file.sync_all()
}

#[test]
fn a_fetch_dropped_mid_write_still_finishes_the_write_and_the_trim() {
    let dir = temp_dir("cancel");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("old.img"), vec![b'i'; 1 << 20]).unwrap();
    aged(&dir.join("old.img"), 1);
    let cache = CoverCache::on(
        Disk {
            sync_file: gated_sync,
            ..Disk::SYSTEM
        },
        &dir,
        1,
        img,
    );
    let cover = CoverRef::Artwork("8a2c".into());
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let gate = SYNC_GATE.lock().unwrap();
    rt.block_on(async {
        let t = replying(b"img jpeg");
        tokio::select! {
            _ = cache.fetch(&t, &cover, 300) => panic!("the write is held"),
            permit = WRITING.acquire() => permit.unwrap().forget(),
        }
    });
    drop(gate);
    // Dropping the runtime waits for its blocking tasks.
    drop(rt);
    assert_eq!(names(&dir), [cover_cache_key(&cover, 300)]);
    assert_eq!(
        std::fs::read(dir.join(cover_cache_key(&cover, 300))).unwrap(),
        b"img jpeg"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

#[tokio::test]
async fn a_part_in_flight_is_neither_counted_nor_evicted() {
    let dir = temp_dir("inflight");
    std::fs::create_dir_all(&dir).unwrap();
    let part = "x.img.12.0.part";
    std::fs::write(dir.join(part), vec![b'i'; 2 << 20]).unwrap();
    aged(&dir.join(part), 1);
    std::fs::write(dir.join("old.img"), vec![b'i'; 1 << 20]).unwrap();
    aged(&dir.join("old.img"), 2);
    let cache = CoverCache::new(&dir, 2, img);
    let cover = CoverRef::Artwork("8a2c".into());
    cache.fetch(&replying(b"img"), &cover, 64).await.unwrap();
    assert_eq!(
        names(&dir),
        [cover_cache_key(&cover, 64), "old.img".into(), part.into()]
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_cover_too_large_names_its_bound() {
    assert_eq!(
        CoverError::TooLarge(MAX_ENCODED).to_string(),
        "cover over 8388608 bytes"
    );
}

static SYNCS: AtomicUsize = AtomicUsize::new(0);

#[tokio::test]
async fn a_cover_is_synced_once_and_only_then_named() {
    let dir = temp_dir("sync");
    let disk = Disk {
        sync_file: |file| {
            SYNCS.fetch_add(1, Ordering::Relaxed);
            let link = format!("/proc/self/fd/{}", file.as_raw_fd());
            let name = std::fs::read_link(link)?;
            assert_eq!(name.extension().unwrap(), "part", "named before the sync");
            assert_eq!(file.metadata()?.len(), 8, "synced before the last byte");
            file.sync_all()
        },
        ..Disk::SYSTEM
    };
    let cache = CoverCache::on(disk, &dir, 1, img);
    let cover = CoverRef::Artwork("8a2c".into());
    cache
        .fetch(&replying(b"img jpeg"), &cover, 300)
        .await
        .unwrap();
    assert_eq!(names(&dir), [cover_cache_key(&cover, 300)]);
    assert_eq!(SYNCS.load(Ordering::Relaxed), 1);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[tokio::test]
async fn a_cover_whose_sync_failed_is_shown_but_not_cached() {
    let dir = temp_dir("nosync");
    let disk = Disk {
        sync_file: |_| Err(io::Error::other("no fsync")),
        ..Disk::SYSTEM
    };
    let cache = CoverCache::on(disk, &dir, 1, img);
    let cover = CoverRef::Artwork("8a2c".into());
    let shown = cache.fetch(&replying(b"img jpeg"), &cover, 300).await;
    assert_eq!(shown.unwrap(), b"img jpeg");
    assert!(names(&dir).is_empty());
    std::fs::remove_dir_all(&dir).unwrap();
}

fn small_fs(_: &Path) -> io::Result<Space> {
    Ok(Space {
        size: 8 << 20,
        free: 6 << 20,
    })
}

fn full_fs(_: &Path) -> io::Result<Space> {
    Ok(Space {
        size: 8 << 20,
        free: RESERVE + 2,
    })
}

#[tokio::test]
async fn the_cache_takes_a_quarter_of_a_small_filesystem_at_most() {
    let dir = temp_dir("share");
    std::fs::create_dir_all(&dir).unwrap();
    let mib = vec![b'i'; 1 << 20];
    for (name, age) in [("a.img", 1), ("b.img", 2), ("c.img", 3)] {
        std::fs::write(dir.join(name), &mib).unwrap();
        aged(&dir.join(name), age);
    }
    let cache = CoverCache::on(
        Disk {
            space: small_fs,
            ..Disk::SYSTEM
        },
        &dir,
        32,
        img,
    );
    cache.clean().await.unwrap();
    assert_eq!(names(&dir), ["c.img"]);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[tokio::test]
async fn a_cover_that_would_eat_the_reserve_is_shown_but_not_written() {
    let dir = temp_dir("reserve");
    let cache = CoverCache::on(
        Disk {
            space: full_fs,
            ..Disk::SYSTEM
        },
        &dir,
        32,
        img,
    );
    let cover = CoverRef::Artwork("8a2c".into());
    assert_eq!(
        cache.fetch(&replying(b"img"), &cover, 300).await.unwrap(),
        b"img"
    );
    assert!(names(&dir).is_empty(), "nothing written, no .part");
    // Two bytes still fit above the reserve.
    let fits = CoverCache {
        readable: |b| b.starts_with(b"i"),
        ..cache
    };
    fits.fetch(&replying(b"im"), &cover, 300).await.unwrap();
    assert_eq!(names(&dir), [cover_cache_key(&cover, 300)]);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[tokio::test]
async fn an_unknown_filesystem_size_keeps_the_configured_bound() {
    let dir = temp_dir("nostat");
    std::fs::create_dir_all(&dir).unwrap();
    for (name, age) in [("a.img", 1), ("b.img", 2)] {
        std::fs::write(dir.join(name), vec![b'i'; 600 << 10]).unwrap();
        aged(&dir.join(name), age);
    }
    let cache = CoverCache::on(
        Disk {
            space: |_| Err(io::Error::other("no statvfs")),
            ..Disk::SYSTEM
        },
        &dir,
        1,
        img,
    );
    cache.clean().await.unwrap();
    assert_eq!(names(&dir), ["b.img"]);
    // Nor is a cover written on a filesystem whose free space is unknown.
    let cover = CoverRef::Artwork("8a2c".into());
    cache.fetch(&replying(b"img"), &cover, 300).await.unwrap();
    assert_eq!(names(&dir), ["b.img"]);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[tokio::test]
async fn a_missing_folder_is_clean() {
    let dir = temp_dir("none");
    CoverCache::new(&dir, 32, img).clean().await.unwrap();
    assert!(!dir.exists());
}

#[tokio::test]
async fn an_entry_over_the_encoded_bound_is_replaced_without_being_kept() {
    let dir = temp_dir("over");
    std::fs::create_dir_all(&dir).unwrap();
    let cache = CoverCache::new(&dir, 32, img);
    let cover = CoverRef::Artwork("8a2c".into());
    let path = dir.join(cover_cache_key(&cover, 300));
    let entry = |len: u64| {
        std::fs::write(&path, b"img").unwrap();
        let file = std::fs::File::options().write(true).open(&path).unwrap();
        file.set_len(len).unwrap();
    };
    let t = replying(b"img jpeg");
    entry(MAX_ENCODED as u64);
    let kept = cache.fetch(&t, &cover, 300).await.unwrap();
    assert_eq!((kept.len(), t.asked.borrow().len()), (MAX_ENCODED, 0));

    entry(MAX_ENCODED as u64 + 1);
    assert_eq!(cache.fetch(&t, &cover, 300).await.unwrap(), b"img jpeg");
    assert_eq!(std::fs::read(&path).unwrap(), b"img jpeg");

    // Removed even when the server has nothing better to give.
    entry(1 << 40);
    assert!(cache.fetch(&Covers::default(), &cover, 300).await.is_err());
    assert!(!path.exists());
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A device announces no size and never ends: only the bound on the bytes read stops it.
#[tokio::test]
async fn an_entry_that_hides_its_size_is_not_read_past_the_bound() {
    let dir = temp_dir("endless");
    std::fs::create_dir_all(&dir).unwrap();
    let cache = CoverCache::new(&dir, 32, |b| !b.is_empty());
    let cover = CoverRef::Artwork("8a2c".into());
    let path = dir.join(cover_cache_key(&cover, 300));
    std::os::unix::fs::symlink("/dev/zero", &path).unwrap();
    let shown = cache.fetch(&replying(b"img"), &cover, 300).await.unwrap();
    assert_eq!(shown, b"img");
    assert!(path.symlink_metadata().unwrap().is_file());
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Turns a wait that would never end into a failure; no test runs that long.
const STUCK: Duration = Duration::from_secs(60);

/// Covers from their download to the end of their write.
static ALIVE: AtomicUsize = AtomicUsize::new(0);
static HELD: Semaphore = Semaphore::const_new(0);
static GO: Semaphore = Semaphore::const_new(0);

/// Lets the held writes end when an assertion fails: the runtime waits for them.
struct Release;

impl Drop for Release {
    fn drop(&mut self) {
        GO.close();
    }
}

#[test]
fn fetches_cancelled_during_their_write_leave_one_cover_alive() {
    let dir = temp_dir("alive");
    let witness_dir = temp_dir("alive-witness");
    let disk = Disk {
        sync_file: |_| {
            HELD.add_permits(1);
            if let Ok(go) = tokio::runtime::Handle::current().block_on(GO.acquire()) {
                go.forget();
            }
            ALIVE.fetch_sub(1, Ordering::SeqCst);
            Ok(())
        },
        ..Disk::SYSTEM
    };
    let cache = CoverCache::on(disk, &dir, 32, img);
    // A held write leaves one thread: the witness ends after all that was asked before it.
    let rt = tokio::runtime::Builder::new_current_thread()
        .max_blocking_threads(2)
        .enable_time()
        .build()
        .unwrap();
    let _release = Release;
    let fetches = async {
        let t = Covers {
            on_get: Some(|| {
                assert_eq!(ALIVE.fetch_add(1, Ordering::SeqCst), 0, "two covers alive");
            }),
            ..replying(b"img")
        };
        let other = replying(b"img");
        let cover = |i: u32| CoverRef::Artwork(format!("{i}"));
        for i in 0..4 {
            let (this, next) = (cover(i), cover(i + 1));
            tokio::select! {
                _ = cache.fetch(&t, &this, 300) => panic!("the write is held"),
                held = HELD.acquire() => held.unwrap().forget(),
            }
            let witness = CoverCache::new(&witness_dir, 32, img);
            tokio::select! {
                biased;
                _ = cache.fetch(&t, &next, 300) => panic!("read during the write"),
                shown = witness.fetch(&other, &next, 300) => assert!(shown.is_ok()),
            }
            assert_eq!(
                ALIVE.load(Ordering::SeqCst),
                1,
                "only the cover being written"
            );
            GO.add_permits(1);
        }
        GO.add_permits(1);
        cache.fetch(&t, &cover(9), 300).await.unwrap();
    };
    rt.block_on(async { tokio::time::timeout(STUCK, fetches).await })
        .expect("a fetch waits for ever");
    assert_eq!(ALIVE.load(Ordering::SeqCst), 0);
    drop(rt);
    std::fs::remove_dir_all(&dir).unwrap();
    std::fs::remove_dir_all(&witness_dir).unwrap();
}

#[tokio::test]
async fn a_write_that_panics_does_not_block_the_next_ones() {
    static PANICS: AtomicUsize = AtomicUsize::new(1);
    let dir = temp_dir("panic");
    let disk = Disk {
        sync_file: |_| {
            let panics = PANICS.swap(0, Ordering::Relaxed);
            assert_eq!(panics, 0, "a write that panics");
            Ok(())
        },
        ..Disk::SYSTEM
    };
    let cache = CoverCache::on(disk, &dir, 32, img);
    let cover = CoverRef::Artwork("8a2c".into());
    let t = replying(b"img");
    assert!(matches!(
        cache.fetch(&t, &cover, 300).await,
        Err(CoverError::Cache(_))
    ));
    let next = tokio::time::timeout(STUCK, cache.fetch(&t, &cover, 300)).await;
    assert_eq!(next.expect("the turn was not given back").unwrap(), b"img");
    assert!(names(&dir).contains(&cover_cache_key(&cover, 300)));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A filesystem of 64 MiB, 8 of them free for an empty folder.
fn shared_fs(dir: &Path) -> io::Result<Space> {
    let used: u64 = std::fs::read_dir(dir)?
        .map(|e| e.unwrap().metadata().unwrap())
        .filter(std::fs::Metadata::is_file)
        .map(|m| m.len())
        .sum();
    Ok(Space {
        size: 64 << 20,
        free: (8 << 20) - used,
    })
}

fn covers_of_a_mib(dir: &Path, files: &[&str]) {
    std::fs::create_dir_all(dir).unwrap();
    for (age, name) in (1..).zip(files) {
        std::fs::write(dir.join(name), vec![b'i'; 1 << 20]).unwrap();
        aged(&dir.join(name), age);
    }
}

fn img_of(len: usize) -> Covers {
    let mut bytes = b"img".to_vec();
    bytes.resize(len, 0);
    replying(&bytes)
}

#[tokio::test]
async fn a_cover_without_room_evicts_the_oldest_until_it_fits() {
    let dir = temp_dir("room");
    covers_of_a_mib(&dir, &["a.img", "b.img", "c.img", "d.img", "e.img"]);
    std::fs::create_dir(dir.join("other")).unwrap();
    let disk = Disk {
        space: shared_fs,
        ..Disk::SYSTEM
    };
    let cache = CoverCache::on(disk, &dir, 32, img);
    let cover = CoverRef::Artwork("8a2c".into());
    // 3 MiB are free: two covers have to go to write 3 MiB and keep the reserve, two more for
    // the margin.
    cache.fetch(&img_of(3 << 20), &cover, 300).await.unwrap();
    let key = cover_cache_key(&cover, 300);
    let mut left = ["e.img", "other", &key];
    left.sort_unstable();
    assert_eq!(names(&dir), left);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[tokio::test]
async fn a_cover_that_never_fits_is_tried_twice_and_touches_only_covers() {
    static TRIES: AtomicUsize = AtomicUsize::new(0);
    let dir = temp_dir("never");
    covers_of_a_mib(&dir, &["a.img", "b.img"]);
    std::fs::create_dir(dir.join("other")).unwrap();
    let state = dir.with_extension("state");
    std::fs::write(&state, b"alarms").unwrap();
    // Space for the check, none for the write itself.
    let disk = Disk {
        sync_file: |_| {
            TRIES.fetch_add(1, Ordering::Relaxed);
            Err(io::ErrorKind::StorageFull.into())
        },
        space: |_| {
            Ok(Space {
                size: 64 << 20,
                free: 8 << 20,
            })
        },
        ..Disk::SYSTEM
    };
    let cover = CoverRef::Artwork("8a2c".into());
    let cache = CoverCache::on(disk, &dir, 32, img);
    let shown = cache.fetch(&replying(b"img"), &cover, 300).await.unwrap();
    assert_eq!(shown, b"img");
    assert_eq!(TRIES.load(Ordering::Relaxed), 2);
    // A full write with the room there is costs the oldest cover.
    assert_eq!(names(&dir), ["b.img", "other"]);

    let full = Disk {
        space: full_fs,
        ..Disk::SYSTEM
    };
    let cache = CoverCache::on(full, &dir, 32, img);
    let shown = cache.fetch(&replying(b"img"), &cover, 300).await.unwrap();
    assert_eq!(shown, b"img");
    assert_eq!(names(&dir), ["other"], "every cover went, and nothing else");
    assert_eq!(std::fs::read(&state).unwrap(), b"alarms");
    std::fs::remove_file(&state).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
}

#[tokio::test]
async fn the_folder_is_read_again_only_to_evict() {
    let dir = temp_dir("count");
    covers_of_a_mib(&dir, &["a.img", "b.img", "c.img", "d.img"]);
    let cache = CoverCache::new(&dir, 8, img);
    cache.clean().await.unwrap();
    let store = async |i: u32| {
        let cover = CoverRef::Artwork(format!("{i}"));
        cache.fetch(&img_of(1 << 20), &cover, 300).await.unwrap();
        names(&dir).len()
    };
    // Put there by something else: not seen while the known covers stay under the bound.
    std::fs::write(dir.join("stray.img"), vec![b'i'; 5 << 20]).unwrap();
    aged(&dir.join("stray.img"), 9);
    for i in 0..4 {
        assert_eq!(store(i).await, 6 + i as usize);
    }
    // The ninth known cover: 14 MiB are found, cut to 7.
    assert_eq!(store(4).await, 5);
    assert!(!dir.join("stray.img").exists());
    for i in 5..8 {
        assert_eq!(store(i).await, 1 + i as usize);
    }
    assert_eq!(store(8).await, 7, "cut below the bound");
    // The margin takes the next cover without another eviction.
    std::fs::write(dir.join("late.img"), b"i").unwrap();
    aged(&dir.join("late.img"), 0);
    assert_eq!(store(9).await, 9);
    store(10).await;
    assert!(!dir.join("late.img").exists());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[tokio::test]
async fn covers_removed_by_hand_do_not_lower_the_bound() {
    let dir = temp_dir("removed");
    covers_of_a_mib(&dir, &["a.img", "b.img", "c.img", "d.img"]);
    let cache = CoverCache::new(&dir, 4, img);
    cache.clean().await.unwrap();
    for name in ["a.img", "b.img", "c.img"] {
        std::fs::remove_file(dir.join(name)).unwrap();
    }
    for i in 0..3 {
        let cover = CoverRef::Artwork(format!("{i}"));
        cache.fetch(&img_of(1 << 20), &cover, 300).await.unwrap();
    }
    assert_eq!(names(&dir).len(), 4, "nothing evicted below the bound");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[tokio::test]
async fn a_cover_that_cannot_be_removed_does_not_stop_the_eviction() {
    let dir = temp_dir("stuck");
    covers_of_a_mib(&dir, &["a.img", "b.img", "c.img", "d.img"]);
    let disk = Disk {
        remove: |path| {
            if path.ends_with("a.img") {
                return Err(io::ErrorKind::PermissionDenied.into());
            }
            crate::folder::remove(path)
        },
        ..Disk::SYSTEM
    };
    let cache = CoverCache::on(disk, &dir, 4, img);
    let cover = CoverRef::Artwork("8a2c".into());
    cache.fetch(&img_of(1 << 20), &cover, 300).await.unwrap();
    let key = cover_cache_key(&cover, 300);
    let mut expected = ["a.img", "d.img", &key];
    expected.sort_unstable();
    assert_eq!(names(&dir), expected);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[tokio::test]
async fn a_cover_gone_since_the_folder_was_listed_is_ignored() {
    let dir = temp_dir("gone");
    covers_of_a_mib(&dir, &["a.img", "b.img"]);
    let disk = Disk {
        metadata: |entry| {
            if entry.file_name() == "a.img" {
                std::fs::remove_file(entry.path())?;
            }
            entry.metadata()
        },
        ..Disk::SYSTEM
    };
    CoverCache::on(disk, &dir, 32, img).clean().await.unwrap();
    assert_eq!(names(&dir), ["b.img"]);
    std::fs::remove_dir_all(&dir).unwrap();
}
