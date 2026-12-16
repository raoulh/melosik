//! Cover art downloads, resized by the server and cached in a folder given by the caller.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use tokio::io::AsyncWriteExt;

use melosik_core::CoverRef;
use melosik_lms::{Transport, TransportError, cover_cache_key, cover_url};

#[derive(Debug, thiserror::Error)]
pub enum CoverError {
    /// A missing cover is a 404 here: the UI shows its "no cover" state.
    #[error(transparent)]
    Transport(#[from] TransportError),
    #[error("cover cache: {0}")]
    Cache(#[from] io::Error),
}

static PART_SEQ: AtomicU64 = AtomicU64::new(0);

/// The cover at `size`, from `cache_dir` when already fetched.
pub async fn fetch_cover<T: Transport>(
    transport: &T,
    cache_dir: &Path,
    cover: &CoverRef,
    size: u32,
) -> Result<Vec<u8>, CoverError> {
    let path = cache_dir.join(cover_cache_key(cover, size));
    match tokio::fs::read(&path).await {
        Ok(bytes) if !bytes.is_empty() => return Ok(bytes),
        // Left empty by a filesystem that lost the data after the rename: a miss.
        Ok(_) => tokio::fs::remove_file(&path).await?,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e.into()),
    }
    let bytes = transport.get(&cover_url(cover, size)).await?;
    if bytes.is_empty() {
        return Err(TransportError::Empty.into());
    }
    tokio::fs::create_dir_all(cache_dir).await?;
    // Unique per fetch: concurrent fetches of one cover must not share a `.part`.
    let seq = PART_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp: PathBuf = path.with_extension(format!("{}.{seq}.part", std::process::id()));
    // Data synced before the rename and the folder after it: a power cut leaves the old
    // state or the whole cover, never a renamed empty file.
    let mut file = tokio::fs::File::create(&tmp).await?;
    file.write_all(&bytes).await?;
    file.sync_all().await?;
    drop(file);
    tokio::fs::rename(&tmp, &path).await?;
    tokio::fs::File::open(cache_dir).await?.sync_all().await?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::future::{Future, ready};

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

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("melosik-cover-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[tokio::test]
    async fn covers_are_fetched_once_then_read_from_the_cache() {
        let dir = temp_dir("hit");
        let t = Covers {
            reply: Some(b"jpeg".to_vec()),
            ..Default::default()
        };
        let cover = CoverRef::Artwork("8a2c".into());
        assert_eq!(fetch_cover(&t, &dir, &cover, 300).await.unwrap(), b"jpeg");
        assert_eq!(fetch_cover(&t, &dir, &cover, 300).await.unwrap(), b"jpeg");
        assert_eq!(*t.asked.borrow(), ["/music/8a2c/cover_300x300_m"]);
        let files: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(
            files,
            [std::ffi::OsString::from(cover_cache_key(&cover, 300))]
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[tokio::test]
    async fn missing_or_empty_covers_are_errors_and_not_cached() {
        let dir = temp_dir("miss");
        let cover = CoverRef::Remote("http://x/y.png".into());
        let missing = Covers::default();
        assert!(matches!(
            fetch_cover(&missing, &dir, &cover, 64).await,
            Err(CoverError::Transport(TransportError::Status(404)))
        ));
        let empty = Covers {
            reply: Some(Vec::new()),
            ..Default::default()
        };
        assert!(matches!(
            fetch_cover(&empty, &dir, &cover, 64).await,
            Err(CoverError::Transport(TransportError::Empty))
        ));
        assert!(!dir.exists());
        assert!(matches!(
            missing.post("/", Vec::new()).await,
            Err(TransportError::Status(405))
        ));
    }

    #[tokio::test]
    async fn an_empty_cached_file_is_a_miss() {
        let dir = temp_dir("emptyfile");
        let cover = CoverRef::Artwork("8a2c".into());
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(cover_cache_key(&cover, 300)), b"").unwrap();
        let t = Covers {
            reply: Some(b"jpeg".to_vec()),
            ..Default::default()
        };
        assert_eq!(fetch_cover(&t, &dir, &cover, 300).await.unwrap(), b"jpeg");
        assert_eq!(t.asked.borrow().len(), 1);
        let kept = std::fs::read(dir.join(cover_cache_key(&cover, 300))).unwrap();
        assert_eq!(kept, b"jpeg");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[tokio::test]
    async fn unusable_cache_is_reported() {
        let file = temp_dir("file");
        std::fs::write(&file, b"x").unwrap();
        let t = Covers {
            reply: Some(b"png".to_vec()),
            ..Default::default()
        };
        let r = fetch_cover(&t, &file, &CoverRef::Server("a.png".into()), 32).await;
        assert!(matches!(r, Err(CoverError::Cache(_))));
        assert!(
            t.asked.borrow().is_empty(),
            "a cache read error must not fall through to the server"
        );
        std::fs::remove_file(&file).unwrap();
    }
}
