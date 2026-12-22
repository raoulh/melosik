//! The folder of cached covers, kept under its bound.

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::SystemTime;

/// The cache takes at most this share of its filesystem, whatever `cover_cache_mb` says:
/// it may share a small partition, or a tmpfs, with the alarms and settings.
const FS_SHARE: u64 = 4;

/// A cover is not written when it would leave less than this free on the filesystem.
pub(super) const RESERVE: u64 = 2 << 20;

/// A full cache is cut this share below its bound: the next covers are then written without
/// reading the folder again.
const MARGIN: u64 = 8;

static PART_SEQ: AtomicU64 = AtomicU64::new(0);

const PART: &str = "part";

#[derive(Clone, Copy, Debug)]
pub(super) struct Space {
    pub(super) size: u64,
    pub(super) free: u64,
}

/// The calls a test replaces to reach the failure paths of the folder.
#[derive(Clone, Copy)]
pub(super) struct Disk {
    pub(super) sync_file: fn(&std::fs::File) -> io::Result<()>,
    pub(super) space: fn(&Path) -> io::Result<Space>,
    pub(super) remove: fn(&Path) -> io::Result<()>,
    pub(super) metadata: fn(&std::fs::DirEntry) -> io::Result<std::fs::Metadata>,
}

impl Disk {
    pub(super) const SYSTEM: Self = Self {
        sync_file: std::fs::File::sync_all,
        space: |dir| {
            let st = rustix::fs::statvfs(dir)?;
            Ok(Space {
                size: st.f_blocks.saturating_mul(st.f_frsize),
                free: st.f_bavail.saturating_mul(st.f_frsize),
            })
        },
        remove,
        metadata: std::fs::DirEntry::metadata,
    };
}

pub(super) struct Folder {
    pub(super) dir: PathBuf,
    budget: u64,
    disk: Disk,
    /// Bytes of the covers, `None` until the folder is read. Files added or removed by hand
    /// are only seen at the next eviction, which reads the folder.
    held: Mutex<Option<u64>>,
}

impl Folder {
    pub(super) fn new(dir: PathBuf, budget_mb: u32, disk: Disk) -> Self {
        Self {
            dir,
            budget: u64::from(budget_mb) << 20,
            disk,
            held: Mutex::new(None),
        }
    }

    /// Removes the `.part` files a power cut left, then trims the folder to its bound.
    pub(super) fn clean(&self) -> io::Result<()> {
        let mut held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        *held = None;
        for (path, ..) in self.entries(true)? {
            if is_part(&path) {
                remove(&path)?;
            }
        }
        *held = Some(self.trim(None)?);
        Ok(())
    }

    /// Writes a cover, evicting the oldest ones to make room for it.
    pub(super) fn put(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        let mut held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        // Taken until the end: after an error on the way, the next cover reads the folder.
        let mut total = match held.take() {
            Some(total) => total,
            None => self.evict(None, |_| false)?,
        };
        let mut written = self.write(path, bytes);
        if matches!(&written, Err(e) if e.kind() == io::ErrorKind::StorageFull) {
            // Room for the covers to come too, or each of them would read the folder again.
            let margin = self.bound() / MARGIN;
            let mut spare = 0;
            // Refused with the room there is: a filesystem out of inodes, one file has to go.
            let forced = matches!(self.fits(bytes, 0), Ok(true));
            let mut before = None;
            total = self.evict(None, |total| {
                let short = matches!(self.fits(bytes, spare), Ok(false));
                if short {
                    spare = margin;
                }
                (forced && total == *before.get_or_insert(total)) || short
            })?;
            written = self.write(path, bytes);
        }
        if written.is_ok() {
            // A cover written over another one counts twice until the next eviction.
            total = total.saturating_add(size(bytes));
            if total > self.bound() {
                total = self.trim(Some(path))?;
            }
        }
        *held = Some(total);
        written
    }

    /// The configured bound, cut to a share of the filesystem it lives on.
    fn bound(&self) -> u64 {
        match (self.disk.space)(&self.dir) {
            Ok(space) => self.budget.min(space.size / FS_SHARE),
            Err(_) => self.budget,
        }
    }

    fn fits(&self, bytes: &[u8], spare: u64) -> io::Result<bool> {
        let need = size(bytes).saturating_add(RESERVE).saturating_add(spare);
        Ok((self.disk.space)(&self.dir)?.free >= need)
    }

    /// Cuts a folder over its bound below it, never `keep`, just written.
    fn trim(&self, keep: Option<&Path>) -> io::Result<u64> {
        let bound = self.bound();
        let mut goal = bound;
        self.evict(keep, |total| {
            let over = total > goal;
            if over {
                goal = bound - bound / MARGIN;
            }
            over
        })
    }

    /// Removes the covers written first while `over` says so of what is left, and returns
    /// what is left.
    fn evict(&self, keep: Option<&Path>, mut over: impl FnMut(u64) -> bool) -> io::Result<u64> {
        let mut entries = self.entries(false)?;
        let mut total: u64 = entries.iter().map(|(_, len, _)| len).sum();
        entries.sort_by_key(|(_, _, at)| *at);
        for (path, len, _) in entries {
            if !over(total) {
                break;
            }
            if Some(path.as_path()) == keep {
                continue;
            }
            match (self.disk.remove)(&path) {
                Ok(()) => total -= len,
                Err(e) => {
                    tracing::warn!(error = %e, path = %path.display(), "cover not evicted");
                }
            }
        }
        Ok(total)
    }

    fn entries(&self, parts: bool) -> io::Result<Vec<(PathBuf, u64, SystemTime)>> {
        let read = match std::fs::read_dir(&self.dir) {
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
            let meta = match (self.disk.metadata)(&entry) {
                // Removed since the folder was listed.
                Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
                meta => meta?,
            };
            if meta.is_file() {
                found.push((path, meta.len(), meta.modified()?));
            }
        }
        Ok(found)
    }

    fn write(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        std::fs::create_dir_all(&self.dir)?;
        if !self.fits(bytes, 0)? {
            return Err(io::Error::new(
                io::ErrorKind::StorageFull,
                "cover would leave the filesystem without its reserve",
            ));
        }
        // Unique per write: two caches on one folder must not share a `.part`.
        let seq = PART_SEQ.fetch_add(1, Ordering::Relaxed);
        let tmp = path.with_extension(format!("{}.{seq}.{PART}", std::process::id()));
        // Data synced before the rename: a power cut leaves the old state or the whole cover,
        // never a renamed short file. The folder is not synced: a rename lost to a power cut
        // only costs one more download.
        let written = (|| {
            let mut file = std::fs::File::create(&tmp)?;
            file.write_all(bytes)?;
            (self.disk.sync_file)(&file)?;
            drop(file);
            std::fs::rename(&tmp, path)
        })();
        if written.is_err() {
            std::fs::remove_file(&tmp).ok();
        }
        written
    }
}

fn size(bytes: &[u8]) -> u64 {
    u64::try_from(bytes.len()).unwrap_or(u64::MAX)
}

fn is_part(path: &Path) -> bool {
    path.extension().is_some_and(|e| e == PART)
}

pub(super) fn remove(path: &Path) -> io::Result<()> {
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}
