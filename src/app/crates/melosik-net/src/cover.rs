//! Cover art downloads, resized by the server and cached in a bounded folder.

mod writes;

use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use melosik_core::CoverRef;
use melosik_lms::{Transport, TransportError, cover_cache_key, cover_url};
use tokio::io::AsyncReadExt;
use tokio::task::{JoinHandle, spawn_blocking};

use crate::folder::{Disk, Folder, Load, remove};
use writes::{Writes, Writing};

/// Above this, a cover is refused before it reaches the art thread: its request slot keeps
/// the encoded bytes and the decoder copies them once more, both outside the bound of one
/// preparation.
pub const MAX_ENCODED: usize = 8 << 20;

/// A dropped fetch leaves at most this much of a cached cover in memory, until the read
/// under way ends.
const READ_CHUNK: usize = 256 << 10;

/// Whether bytes would decode, checked without decoding them.
pub type Readable = fn(&[u8]) -> bool;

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

pub struct CoverCache {
    folder: Arc<Folder>,
    writes: Writes,
    readable: Readable,
}

impl CoverCache {
    pub fn new(dir: impl Into<PathBuf>, budget_mb: u32, readable: Readable) -> Self {
        Self::on(Disk::SYSTEM, dir, budget_mb, readable)
    }

    fn on(disk: Disk, dir: impl Into<PathBuf>, budget_mb: u32, readable: Readable) -> Self {
        let budget = Load {
            bytes: u64::from(budget_mb) << 20,
            files: u64::MAX,
        };
        Self {
            folder: Arc::new(Folder::new(dir.into(), budget, disk)),
            writes: Writes::default(),
            readable,
        }
    }

    /// Removes the `.part` files a power cut left, then trims the folder to its bound.
    pub async fn clean(&self) -> io::Result<()> {
        let folder = self.folder.clone();
        spawn_blocking(move || folder.clean())
            .await
            .map_err(io::Error::other)?
    }

    /// Removes every cover that does not come from `server`, the one being written included.
    pub async fn belong_to(&self, server: &str) -> io::Result<()> {
        let turn = self.writes.turn().await;
        let folder = self.folder.clone();
        let server = server.to_owned();
        spawn_blocking(move || {
            let emptied = folder.belong_to(&server);
            drop(turn);
            emptied
        })
        .await
        .map_err(io::Error::other)?
    }

    /// The cover at `size`, from the cache when already fetched. A cache that is full or
    /// broken costs a download, never the cover.
    pub async fn fetch<T: Transport>(
        &self,
        transport: &T,
        cover: &CoverRef,
        size: u32,
    ) -> Result<Vec<u8>, CoverError> {
        if let Some(bytes) = self.on_disk(cover, size).await {
            return Ok(bytes);
        }
        let path = self.path(cover, size);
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
        let turn = self.writes.turn().await;
        let folder = self.folder.clone();
        // A blocking task runs to its end even when this fetch is dropped mid-write, so the
        // `.part` is always renamed or removed and the folder trimmed.
        let mut write = Write {
            task: spawn_blocking(move || {
                if let Err(e) = folder.put(&path, &bytes) {
                    tracing::warn!(error = %e, "cover not cached");
                }
                // In this order: without a fetch to take them, the bytes go before the turn.
                (bytes, turn)
            }),
            writes: &self.writes,
        };
        let (bytes, _turn) = (&mut write.task).await.map_err(io::Error::other)?;
        Ok(bytes)
    }

    /// The cover at `size` when already fetched; the server is not asked.
    pub async fn on_disk(&self, cover: &CoverRef, size: u32) -> Option<Vec<u8>> {
        self.writes.room_to_read().await;
        self.cached(&self.path(cover, size)).await
    }

    fn path(&self, cover: &CoverRef, size: u32) -> PathBuf {
        self.folder.dir.join(cover_cache_key(cover, size))
    }

    /// The cover in the cache, if it can be shown; one that cannot is removed.
    async fn cached(&self, path: &Path) -> Option<Vec<u8>> {
        match read(path).await {
            Ok(Some(bytes)) if (self.readable)(&bytes) => return Some(bytes),
            // An empty entry is what a lost write leaves: the write to come replaces it, and
            // removing it here could delete the cover a concurrent fetch just renamed.
            Ok(Some(bytes)) if bytes.is_empty() => return None,
            Ok(_) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => return None,
            Err(e) => {
                tracing::warn!(error = %e, "cached cover not read");
                return None;
            }
        }
        let path = path.to_owned();
        let removed = spawn_blocking(move || remove(&path)).await;
        if let Err(e) = removed.map_err(io::Error::other).flatten() {
            tracing::warn!(error = %e, "cached cover not removed");
        }
        None
    }
}

/// A cached cover, or `None` over [`MAX_ENCODED`]. The bound also holds on the bytes read:
/// the size announced by the filesystem may be wrong.
async fn read(path: &Path) -> io::Result<Option<Vec<u8>>> {
    let mut file = tokio::fs::File::open(path).await?;
    file.set_max_buf_size(READ_CHUNK);
    let len = usize::try_from(file.metadata().await?.len()).unwrap_or(usize::MAX);
    if len > MAX_ENCODED {
        return Ok(None);
    }
    let mut bytes = Vec::with_capacity(len + 1);
    let limit = MAX_ENCODED as u64 + 1;
    file.take(limit).read_to_end(&mut bytes).await?;
    Ok((bytes.len() <= MAX_ENCODED).then_some(bytes))
}

/// The write of a fetch, which outlives it and keeps the bytes until it ends.
struct Write<'a> {
    task: JoinHandle<(Vec<u8>, Writing)>,
    writes: &'a Writes,
}

impl Drop for Write<'_> {
    fn drop(&mut self) {
        if !self.task.is_finished() {
            self.writes.abandon();
        }
    }
}

#[cfg(test)]
mod tests;
