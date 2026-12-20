//! Cover art downloads, resized by the server and cached in a bounded folder.

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::SystemTime;

use melosik_core::CoverRef;
use melosik_lms::{Transport, TransportError, cover_cache_key, cover_url};

/// Above this, a cover is refused before it reaches the art thread: its request slot keeps
/// the encoded bytes and the decoder copies them once more, both outside the bound of one
/// preparation.
pub const MAX_ENCODED: usize = 8 << 20;

/// Whether bytes would decode, checked without decoding them.
pub type Readable = fn(&[u8]) -> bool;

/// The cache takes at most this share of its filesystem, whatever `cover_cache_mb` says:
/// it may share a small partition, or a tmpfs, with the alarms and settings.
const FS_SHARE: u64 = 4;

/// A cover is not written when it would leave less than this free on the filesystem.
const RESERVE: u64 = 2 << 20;

#[derive(Debug, thiserror::Error)]
pub enum CoverError {
    /// A missing cover is a 404 here: the UI shows its "no cover" state.
    #[error(transparent)]
    Transport(#[from] TransportError),
    #[error("cover cache: {0}")]
    Cache(#[from] io::Error),
    #[error("cover over {0} bytes")]
    TooLarge(usize),
    #[error("cover cannot be decoded")]
    Unreadable,
}

static PART_SEQ: AtomicU64 = AtomicU64::new(0);

const PART: &str = "part";

#[derive(Clone, Copy, Debug)]
struct Space {
    size: u64,
    free: u64,
}

/// The calls a test replaces to reach the failure paths of a write.
#[derive(Clone, Copy)]
struct Disk {
    sync_file: fn(&std::fs::File) -> io::Result<()>,
    sync_dir: fn(&Path) -> io::Result<()>,
    space: fn(&Path) -> io::Result<Space>,
}

impl Disk {
    const SYSTEM: Self = Self {
        sync_file: std::fs::File::sync_all,
        sync_dir: |dir| std::fs::File::open(dir)?.sync_all(),
        space: |dir| {
            let st = rustix::fs::statvfs(dir)?;
            Ok(Space {
                size: st.f_blocks.saturating_mul(st.f_frsize),
                free: st.f_bavail.saturating_mul(st.f_frsize),
            })
        },
    };
}

pub struct CoverCache {
    dir: PathBuf,
    budget: u64,
    readable: Readable,
    disk: Disk,
}

impl CoverCache {
    pub fn new(dir: impl Into<PathBuf>, budget_mb: u32, readable: Readable) -> Self {
        Self {
            dir: dir.into(),
            budget: u64::from(budget_mb) << 20,
            readable,
            disk: Disk::SYSTEM,
        }
    }

    /// Removes the `.part` files a power cut left, then trims the folder to its bound.
    pub async fn clean(&self) -> io::Result<()> {
        let (dir, budget, disk) = (self.dir.clone(), self.budget, self.disk);
        let clean = tokio::task::spawn_blocking(move || {
            for (path, ..) in entries(&dir, true)? {
                if is_part(&path) {
                    remove(&path)?;
                }
            }
            trim(&dir, budget, disk, None)
        });
        clean.await.map_err(io::Error::other)?
    }

    /// The cover at `size`, from the cache when already fetched.
    pub async fn fetch<T: Transport>(
        &self,
        transport: &T,
        cover: &CoverRef,
        size: u32,
    ) -> Result<Vec<u8>, CoverError> {
        let path = self.dir.join(cover_cache_key(cover, size));
        match tokio::fs::read(&path).await {
            Ok(bytes) if (self.readable)(&bytes) => return Ok(bytes),
            // An empty entry is what a lost write leaves: the rename below replaces it, and
            // removing it here could delete the cover a concurrent fetch just renamed.
            Ok(bytes) if bytes.is_empty() => {}
            Ok(_) => match tokio::fs::remove_file(&path).await {
                Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e.into()),
                _ => {}
            },
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
        let bytes = match transport.get(&cover_url(cover, size), MAX_ENCODED).await {
            Err(TransportError::TooLarge(n)) => return Err(CoverError::TooLarge(n)),
            reply => reply?,
        };
        if bytes.is_empty() {
            return Err(TransportError::Empty.into());
        }
        if !(self.readable)(&bytes) {
            return Err(CoverError::Unreadable);
        }
        // A blocking task runs to its end even when this fetch is dropped mid-write, so
        // the `.part` is always renamed or removed and the folder trimmed.
        let (dir, budget, disk) = (self.dir.clone(), self.budget, self.disk);
        let write = tokio::task::spawn_blocking(move || {
            // The cover still shows when the data partition is full or broken.
            if let Err(e) = store(&dir, &path, &bytes, disk) {
                tracing::warn!(error = %e, "cover not cached");
            } else if let Err(e) = trim(&dir, budget, disk, Some(&path)) {
                tracing::warn!(error = %e, "cover cache not trimmed");
            }
            bytes
        });
        Ok(write.await.map_err(io::Error::other)?)
    }
}

fn is_part(path: &Path) -> bool {
    path.extension().is_some_and(|e| e == PART)
}

fn remove(path: &Path) -> io::Result<()> {
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// The configured bound, cut to a share of the filesystem it lives on.
fn bound(dir: &Path, budget: u64, disk: Disk) -> u64 {
    match (disk.space)(dir) {
        Ok(space) => budget.min(space.size / FS_SHARE),
        Err(_) => budget,
    }
}

fn entries(dir: &Path, parts: bool) -> io::Result<Vec<(PathBuf, u64, SystemTime)>> {
    let read = match std::fs::read_dir(dir) {
        Ok(read) => read,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    let mut found = Vec::new();
    for entry in read {
        let entry = entry?;
        let path = entry.path();
        // A `.part` is a write in flight, neither counted nor evicted: its writer renames
        // or removes it, and the start removes those a power cut left.
        if !parts && is_part(&path) {
            continue;
        }
        let meta = entry.metadata()?;
        if meta.is_file() {
            found.push((path, meta.len(), meta.modified()?));
        }
    }
    Ok(found)
}

/// Evicts the oldest covers until the folder fits, never `keep`, just written.
fn trim(dir: &Path, budget: u64, disk: Disk, keep: Option<&Path>) -> io::Result<()> {
    let mut entries = entries(dir, false)?;
    let mut total: u64 = entries.iter().map(|(_, len, _)| len).sum();
    entries.sort_by_key(|(_, _, at)| *at);
    let budget = bound(dir, budget, disk);
    for (path, len, _) in entries {
        if total <= budget {
            break;
        }
        if Some(path.as_path()) != keep {
            remove(&path)?;
            total -= len;
        }
    }
    Ok(())
}

fn store(dir: &Path, path: &Path, bytes: &[u8], disk: Disk) -> io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let len = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
    if (disk.space)(dir)?.free < len.saturating_add(RESERVE) {
        return Err(io::Error::new(
            io::ErrorKind::StorageFull,
            "cover would leave the filesystem without its reserve",
        ));
    }
    // Unique per fetch: concurrent fetches of one cover must not share a `.part`.
    let seq = PART_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp = path.with_extension(format!("{}.{seq}.{PART}", std::process::id()));
    // Data synced before the rename and the folder after it: a power cut leaves the old
    // state or the whole cover, never a renamed empty file.
    let written = (|| {
        let mut file = std::fs::File::create(&tmp)?;
        file.write_all(bytes)?;
        (disk.sync_file)(&file)?;
        drop(file);
        std::fs::rename(&tmp, path)
    })();
    if let Err(e) = written {
        std::fs::remove_file(&tmp).ok();
        return Err(e);
    }
    // The cover is in place: an unsynced folder only risks losing it at a power cut.
    if let Err(e) = (disk.sync_dir)(dir) {
        tracing::warn!(error = %e, "cover cache folder not synced");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::future::{Future, ready};
    use std::time::Duration;

    use super::*;

    #[derive(Default)]
    struct Covers {
        asked: RefCell<Vec<String>>,
        reply: Option<Vec<u8>>,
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
    async fn unusable_cache_is_reported() {
        let file = temp_dir("file");
        std::fs::write(&file, b"x").unwrap();
        let t = replying(b"img png");
        let cache = CoverCache::new(&file, 32, img);
        let r = cache.fetch(&t, &CoverRef::Server("a.png".into()), 32).await;
        assert!(matches!(r, Err(CoverError::Cache(_))));
        assert!(
            t.asked.borrow().is_empty(),
            "a cache read error must not fall through to the server"
        );
        assert!(cache.clean().await.is_err());
        std::fs::remove_file(&file).unwrap();
    }

    #[tokio::test]
    async fn a_failed_write_leaves_no_part() {
        let dir = temp_dir("ro");
        let cover = CoverRef::Artwork("8a2c".into());
        // The entry's name is taken by a folder: the rename fails.
        std::fs::create_dir_all(dir.join(cover_cache_key(&cover, 300)).join("x")).unwrap();
        let path = dir.join(cover_cache_key(&cover, 300));
        assert!(store(&dir, &path, b"img", Disk::SYSTEM).is_err());
        assert_eq!(names(&dir), [cover_cache_key(&cover, 300)], "no .part left");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[tokio::test]
    async fn the_cache_keeps_to_its_bound_oldest_first() {
        let dir = temp_dir("bound");
        std::fs::create_dir_all(&dir).unwrap();
        let mib = vec![b'i'; 1 << 20];
        for (name, age) in [("old.img", 1), ("mid.img", 2), ("new.img", 3)] {
            std::fs::write(dir.join(name), &mib).unwrap();
            aged(&dir.join(name), age);
        }
        std::fs::write(dir.join("x.img.12.0.part"), b"half").unwrap();
        let cache = CoverCache::new(&dir, 2, img);
        cache.clean().await.unwrap();
        assert_eq!(names(&dir), ["mid.img", "new.img"]);

        let cover = CoverRef::Artwork("8a2c".into());
        let mut big = b"img".to_vec();
        big.resize(1 << 20, 0);
        cache.fetch(&replying(&big), &cover, 300).await.unwrap();
        assert_eq!(
            names(&dir),
            [cover_cache_key(&cover, 300), "new.img".into()]
        );

        // A cover over the whole bound is kept until the next one replaces it.
        let tiny = CoverCache::new(&dir, 0, img);
        tiny.fetch(&replying(b"img"), &cover, 64).await.unwrap();
        assert_eq!(names(&dir), [cover_cache_key(&cover, 64)]);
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
        let cache = CoverCache {
            disk: Disk {
                sync_file: gated_sync,
                ..Disk::SYSTEM
            },
            ..CoverCache::new(&dir, 1, img)
        };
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

    #[tokio::test]
    async fn an_unsynced_folder_still_caches_and_trims() {
        let dir = temp_dir("nosync");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("old.img"), vec![b'i'; 1 << 20]).unwrap();
        aged(&dir.join("old.img"), 1);
        let cache = CoverCache {
            disk: Disk {
                sync_dir: |_| Err(io::Error::other("no fsync on this folder")),
                ..Disk::SYSTEM
            },
            ..CoverCache::new(&dir, 1, img)
        };
        let cover = CoverRef::Artwork("8a2c".into());
        let t = replying(b"img jpeg");
        assert_eq!(cache.fetch(&t, &cover, 300).await.unwrap(), b"img jpeg");
        assert_eq!(names(&dir), [cover_cache_key(&cover, 300)]);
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
        let cache = CoverCache {
            disk: Disk {
                space: small_fs,
                ..Disk::SYSTEM
            },
            ..CoverCache::new(&dir, 32, img)
        };
        cache.clean().await.unwrap();
        assert_eq!(names(&dir), ["b.img", "c.img"]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[tokio::test]
    async fn a_cover_that_would_eat_the_reserve_is_shown_but_not_written() {
        let dir = temp_dir("reserve");
        let cache = CoverCache {
            disk: Disk {
                space: full_fs,
                ..Disk::SYSTEM
            },
            ..CoverCache::new(&dir, 32, img)
        };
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
            std::fs::write(dir.join(name), vec![b'i'; 1 << 20]).unwrap();
            aged(&dir.join(name), age);
        }
        let cache = CoverCache {
            disk: Disk {
                space: |_| Err(io::Error::other("no statvfs")),
                ..Disk::SYSTEM
            },
            ..CoverCache::new(&dir, 1, img)
        };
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
}
