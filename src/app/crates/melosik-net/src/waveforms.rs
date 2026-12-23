//! The waveforms already computed, one small file per track in a folder bounded in files.

use std::io;
use std::path::PathBuf;

use melosik_core::{Waveform, WaveformKey};

use crate::folder::{Disk, Folder, Load, remove};

/// The most files kept, the oldest evicted first.
pub const MAX_FILES: u64 = 2000;

/// To be changed with the way levels are computed, or when more files can be decoded: what is
/// kept is then computed again.
const MAGIC: &[u8; 4] = b"MWF1";
const LEVELS: u8 = b'L';
const NEVER: u8 = b'N';
const HEADER: usize = MAGIC.len() + 1;
const MAX_SIZE: usize = HEADER + Waveform::LEVELS;

/// What is known of a track.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kept {
    Levels(Waveform),
    /// No waveform will ever come from this file.
    Never,
}

impl Kept {
    fn parse(bytes: &[u8]) -> Option<Self> {
        match bytes.strip_prefix(MAGIC)?.split_first()? {
            (&LEVELS, levels) => Some(Self::Levels(Waveform::new(levels.try_into().ok()?))),
            (&NEVER, []) => Some(Self::Never),
            _ => None,
        }
    }

    fn bytes(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(MAX_SIZE);
        bytes.extend(MAGIC);
        match self {
            Self::Levels(wave) => {
                bytes.push(LEVELS);
                bytes.extend(wave.levels());
            }
            Self::Never => bytes.push(NEVER),
        }
        bytes
    }
}

/// Every call works on the disk of the caller's thread. A folder that is full or cannot be
/// written is logged and costs only the next computation.
pub struct WaveformCache {
    folder: Folder,
}

impl WaveformCache {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self::on(Disk::SYSTEM, dir)
    }

    fn on(disk: Disk, dir: impl Into<PathBuf>) -> Self {
        let budget = Load {
            // Also what a full partition makes the folder give back: a share of its own size,
            // not of the partition.
            bytes: MAX_FILES * MAX_SIZE as u64,
            files: MAX_FILES,
        };
        Self {
            folder: Folder::new(dir.into(), budget, disk),
        }
    }

    /// Removes the `.part` files a power cut left, then trims the folder to its bound.
    pub fn clean(&self) {
        if let Err(e) = self.folder.clean() {
            tracing::warn!(error = %e, "waveform cache not cleaned");
        }
    }

    /// A file that is not a whole waveform is removed.
    pub fn get(&self, key: &WaveformKey) -> Option<Kept> {
        let path = self.path(key);
        match read(&path) {
            Ok(bytes) => {
                if let Some(kept) = Kept::parse(&bytes) {
                    return Some(kept);
                }
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => return None,
            Err(e) => {
                tracing::warn!(error = %e, "cached waveform not read");
                return None;
            }
        }
        if let Err(e) = remove(&path) {
            tracing::warn!(error = %e, "cached waveform not removed");
        }
        None
    }

    pub fn put(&self, key: &WaveformKey, kept: &Kept) {
        if let Err(e) = self.folder.put(&self.path(key), &kept.bytes()) {
            tracing::warn!(error = %e, "waveform not cached");
        }
    }

    fn path(&self, key: &WaveformKey) -> PathBuf {
        self.folder.dir.join(file_name(key))
    }
}

/// Reads at most one byte more than a waveform, which is enough to refuse the file.
fn read(path: &std::path::Path) -> io::Result<Vec<u8>> {
    use io::Read;
    let mut bytes = Vec::with_capacity(MAX_SIZE + 1);
    std::fs::File::open(path)?
        .take(MAX_SIZE as u64 + 1)
        .read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// FNV-1a on 128 bits: the name is all that tells two tracks apart, so it must not collide, and
/// std's hasher is not stable across releases.
fn file_name(key: &WaveformKey) -> String {
    let mut h: u128 = 0x6c62_272e_07bb_0142_62b8_2175_6295_c58d;
    let duration = key.duration.as_millis().to_le_bytes();
    for b in duration.into_iter().chain(key.url.bytes()) {
        h ^= u128::from(b);
        h = h.wrapping_mul(0x0100_0000_0000_0000_0000_013b);
    }
    format!("{h:032x}.wave")
}

#[cfg(test)]
mod tests;
