//! A folder of cached files, kept under its bound. A file is written whole or not at all.

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::SystemTime;

/// A folder takes at most this share of its filesystem, whatever its bound: it may live on a
/// small partition, or a tmpfs, with the alarms and settings.
const FS_SHARE: u64 = 4;

/// A file is not written when it would leave less than this free on the filesystem.
pub(crate) const RESERVE: u64 = 2 << 20;

/// A full folder is cut this share below its bound: the next files are then written without
/// reading it again.
const MARGIN: u64 = 8;

static PART_SEQ: AtomicU64 = AtomicU64::new(0);

const PART: &str = "part";

/// Names the server the files come from. Neither counted nor evicted.
const OWNER: &str = ".server";

#[derive(Clone, Copy, Debug)]
pub(crate) struct Space {
    pub(crate) size: u64,
    pub(crate) free: u64,
}

/// The calls a test replaces to reach the failure paths of the folder.
#[derive(Clone, Copy)]
pub(crate) struct Disk {
    pub(crate) sync_file: fn(&std::fs::File) -> io::Result<()>,
    pub(crate) space: fn(&Path) -> io::Result<Space>,
    pub(crate) remove: fn(&Path) -> io::Result<()>,
    pub(crate) metadata: fn(&std::fs::DirEntry) -> io::Result<std::fs::Metadata>,
}

impl Disk {
    pub(crate) const SYSTEM: Self = Self {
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

/// What a folder holds, or may hold.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Load {
    pub(crate) bytes: u64,
    pub(crate) files: u64,
}

impl Load {
    fn over(self, bound: Self) -> bool {
        self.bytes > bound.bytes || self.files > bound.files
    }

    fn with_margin(self) -> Self {
        Self {
            bytes: self.bytes - self.bytes / MARGIN,
            files: self.files - self.files / MARGIN,
        }
    }
}

pub(crate) struct Folder {
    pub(crate) dir: PathBuf,
    budget: Load,
    disk: Disk,
    /// `None` until the folder is read. Files added or removed by hand are only seen at the
    /// next eviction, which reads the folder.
    held: Mutex<Option<Load>>,
}

impl Folder {
    pub(crate) fn new(dir: PathBuf, budget: Load, disk: Disk) -> Self {
        Self {
            dir,
            budget,
            disk,
            held: Mutex::new(None),
        }
    }

    /// Removes the `.part` files a power cut left, then trims the folder to its bound.
    pub(crate) fn clean(&self) -> io::Result<()> {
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

    /// Removes every file, except a `.part` being written, unless they come from `server`.
    pub(crate) fn belong_to(&self, server: &str) -> io::Result<()> {
        let owner = self.dir.join(OWNER);
        if std::fs::read(&owner).is_ok_and(|was| was == server.as_bytes()) {
            return Ok(());
        }
        let mut held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        *held = None;
        // Removed first: a power cut on the way empties the folder again, whichever server is
        // next.
        (self.disk.remove)(&owner)?;
        let left = self.evict(None, |_| true)?;
        *held = Some(left);
        if left.files > 0 {
            return Err(io::Error::other(format!(
                "{} files of another server left",
                left.files
            )));
        }
        self.write(&owner, server.as_bytes())
    }

    /// Writes a file, evicting the oldest ones to make room for it.
    pub(crate) fn put(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        let mut held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        // Taken until the end: after an error on the way, the next file reads the folder.
        let mut total = match held.take() {
            Some(total) => total,
            None => self.evict(None, |_| false)?,
        };
        let mut written = self.write(path, bytes);
        if matches!(&written, Err(e) if e.kind() == io::ErrorKind::StorageFull) {
            // Room for the files to come too, or each of them would read the folder again.
            let margin = self.bound().bytes / MARGIN;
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
            // A file written over another one counts twice until the next eviction.
            total.bytes = total.bytes.saturating_add(size(bytes));
            total.files += 1;
            if total.over(self.bound()) {
                total = self.trim(Some(path))?;
            }
        }
        *held = Some(total);
        written
    }

    /// The configured bound, cut to a share of the filesystem it lives on.
    fn bound(&self) -> Load {
        let mut bound = self.budget;
        if let Ok(space) = (self.disk.space)(&self.dir) {
            bound.bytes = bound.bytes.min(space.size / FS_SHARE);
        }
        bound
    }

    fn fits(&self, bytes: &[u8], spare: u64) -> io::Result<bool> {
        let need = size(bytes).saturating_add(RESERVE).saturating_add(spare);
        Ok((self.disk.space)(&self.dir)?.free >= need)
    }

    /// Cuts a folder over its bound below it, never `keep`, just written.
    fn trim(&self, keep: Option<&Path>) -> io::Result<Load> {
        let bound = self.bound();
        let mut goal = bound;
        self.evict(keep, |total| {
            let over = total.over(goal);
            if over {
                goal = bound.with_margin();
            }
            over
        })
    }

    /// Removes the files written first while `over` says so of what is left, and returns
    /// what is left.
    fn evict(&self, keep: Option<&Path>, mut over: impl FnMut(Load) -> bool) -> io::Result<Load> {
        let mut entries = self.entries(false)?;
        let mut total = Load {
            bytes: entries.iter().map(|(_, len, _)| len).sum(),
            files: entries.len() as u64,
        };
        entries.sort_by_key(|(_, _, at)| *at);
        for (path, len, _) in entries {
            if !over(total) {
                break;
            }
            if Some(path.as_path()) == keep {
                continue;
            }
            match (self.disk.remove)(&path) {
                Ok(()) => {
                    total.bytes -= len;
                    total.files -= 1;
                }
                Err(e) => {
                    tracing::warn!(error = %e, path = %path.display(), "cached file not evicted");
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
            if !parts && is_part(&path) || entry.file_name() == OWNER {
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
                "no room left but the reserve of the filesystem",
            ));
        }
        // Unique per write: two caches on one folder must not share a `.part`.
        let seq = PART_SEQ.fetch_add(1, Ordering::Relaxed);
        let tmp = path.with_extension(format!("{}.{seq}.{PART}", std::process::id()));
        // Data synced before the rename: a power cut leaves the old state or the whole file,
        // never a renamed short file. The folder is not synced: a rename lost to a power cut
        // only costs the work of getting it again.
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

pub(crate) fn remove(path: &Path) -> io::Result<()> {
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}
