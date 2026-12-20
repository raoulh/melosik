//! Cover art downloads, resized by the server and cached in a bounded folder.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::SystemTime;

use tokio::io::AsyncWriteExt;

use melosik_core::CoverRef;
use melosik_lms::{Transport, TransportError, cover_cache_key, cover_url};

/// Above this, a cover is refused before it reaches the art thread: its request slot keeps
/// the encoded bytes and the decoder copies them once more, both outside the bound of one
/// preparation.
pub const MAX_ENCODED: usize = 8 << 20;

/// Whether bytes would decode, checked without decoding them.
pub type Readable = fn(&[u8]) -> bool;

#[derive(Debug, thiserror::Error)]
pub enum CoverError {
    /// A missing cover is a 404 here: the UI shows its "no cover" state.
    #[error(transparent)]
    Transport(#[from] TransportError),
    #[error("cover cache: {0}")]
    Cache(#[from] io::Error),
    #[error("cover of {0} bytes is over the bound")]
    TooLarge(usize),
    #[error("cover cannot be decoded")]
    Unreadable,
}

static PART_SEQ: AtomicU64 = AtomicU64::new(0);

const PART: &str = "part";

pub struct CoverCache {
    dir: PathBuf,
    budget: u64,
    readable: Readable,
}

impl CoverCache {
    pub fn new(dir: impl Into<PathBuf>, budget_mb: u32, readable: Readable) -> Self {
        Self {
            dir: dir.into(),
            budget: u64::from(budget_mb) << 20,
            readable,
        }
    }

    /// Removes the `.part` files a power cut left, then trims the folder to its bound.
    pub async fn clean(&self) -> io::Result<()> {
        for (path, ..) in self.entries(true).await? {
            if path.extension().is_some_and(|e| e == PART) {
                remove(&path).await?;
            }
        }
        self.trim(None).await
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
            Ok(_) => remove(&path).await?,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
        let bytes = transport.get(&cover_url(cover, size)).await?;
        if bytes.is_empty() {
            return Err(TransportError::Empty.into());
        }
        if bytes.len() > MAX_ENCODED {
            return Err(CoverError::TooLarge(bytes.len()));
        }
        if !(self.readable)(&bytes) {
            return Err(CoverError::Unreadable);
        }
        // The cover still shows when the data partition is full or broken.
        if let Err(e) = store(&self.dir, &path, &bytes).await {
            tracing::warn!(error = %e, "cover not cached");
        } else if let Err(e) = self.trim(Some(&path)).await {
            tracing::warn!(error = %e, "cover cache not trimmed");
        }
        Ok(bytes)
    }

    async fn entries(&self, parts: bool) -> io::Result<Vec<(PathBuf, u64, SystemTime)>> {
        let mut dir = match tokio::fs::read_dir(&self.dir).await {
            Ok(dir) => dir,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(e),
        };
        let mut found = Vec::new();
        while let Some(entry) = dir.next_entry().await? {
            let path = entry.path();
            // A `.part` is a fetch in flight: never evicted, only cleaned at start.
            if !parts && path.extension().is_some_and(|e| e == PART) {
                continue;
            }
            let meta = entry.metadata().await?;
            if meta.is_file() {
                found.push((path, meta.len(), meta.modified()?));
            }
        }
        Ok(found)
    }

    /// Evicts the oldest entries until the folder fits, never `keep`, just written.
    async fn trim(&self, keep: Option<&Path>) -> io::Result<()> {
        let mut entries = self.entries(false).await?;
        let mut total: u64 = entries.iter().map(|(_, len, _)| len).sum();
        entries.sort_by_key(|(_, _, at)| *at);
        for (path, len, _) in entries {
            if total <= self.budget {
                break;
            }
            if Some(path.as_path()) != keep {
                remove(&path).await?;
                total -= len;
            }
        }
        Ok(())
    }
}

async fn remove(path: &Path) -> io::Result<()> {
    match tokio::fs::remove_file(path).await {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

async fn store(dir: &Path, path: &Path, bytes: &[u8]) -> io::Result<()> {
    tokio::fs::create_dir_all(dir).await?;
    // Unique per fetch: concurrent fetches of one cover must not share a `.part`.
    let seq = PART_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp = path.with_extension(format!("{}.{seq}.{PART}", std::process::id()));
    // Data synced before the rename and the folder after it: a power cut leaves the old
    // state or the whole cover, never a renamed empty file.
    let written = async {
        let mut file = tokio::fs::File::create(&tmp).await?;
        file.write_all(bytes).await?;
        file.sync_all().await?;
        drop(file);
        tokio::fs::rename(&tmp, path).await
    }
    .await;
    if let Err(e) = written {
        remove(&tmp).await.ok();
        return Err(e);
    }
    // The cover is in place: an unsynced folder only risks losing it at a power cut.
    if let Err(e) = sync_dir(dir).await {
        tracing::warn!(error = %e, "cover cache folder not synced");
    }
    Ok(())
}

async fn sync_dir(dir: &Path) -> io::Result<()> {
    tokio::fs::File::open(dir).await?.sync_all().await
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

        fn get(&self, path: &str) -> impl Future<Output = Result<Vec<u8>, TransportError>> {
            self.asked.borrow_mut().push(path.to_owned());
            ready(self.reply.clone().ok_or(TransportError::Status(404)))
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
            Err(CoverError::TooLarge(n)) if n == MAX_ENCODED + 1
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
        assert!(store(&dir, &path, b"img").await.is_err());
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

    #[tokio::test]
    async fn a_missing_folder_is_clean() {
        let dir = temp_dir("none");
        CoverCache::new(&dir, 32, img).clean().await.unwrap();
        assert!(!dir.exists());
    }
}
