//! Cover art thread: decodes, resizes, blurs and darkens a cover away from the UI thread, which
//! only swaps the finished pixel buffers. Memory bounds: docs/software/ui.md, "Cover art".

use std::io::Cursor;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;

use image::{ImageError, ImageFormat, ImageReader, Limits};
use melosik_core::{CoverImages, CoverRef};
use melosik_ui::art::{MAX_SOURCE_SIDE, RgbImage, derive_owned};
use melosik_ui::{CoverPixels, CoverSides};

/// The decoder's own allocations for one cover: a 2048² RGBA image. A 16-bit PNG that large is
/// refused rather than decoded at twice the size.
const MAX_ALLOC: u64 = MAX_SOURCE_SIDE as u64 * MAX_SOURCE_SIDE as u64 * 4;

/// Below the io and audio threads: a cover may wait, a sound gap or a stalled socket may not.
const NICE: i32 = 10;

#[derive(Debug, thiserror::Error)]
pub enum ArtError {
    #[error("{width}×{height} is over {MAX_SOURCE_SIDE} px on a side")]
    TooLarge { width: u32, height: u32 },
    #[error("unreadable: {0}")]
    Unreadable(#[from] ImageError),
    #[error("JPEG cut short: no end marker")]
    Truncated,
    #[error("empty image")]
    Empty,
}

/// Decodes JPEG or PNG to RGB. The size is read from the header first, so an oversized cover
/// costs no pixel allocation.
pub fn decode(bytes: &[u8]) -> Result<RgbImage, ArtError> {
    let open = || {
        ImageReader::new(Cursor::new(bytes))
            .with_guessed_format()
            .map_err(ImageError::IoError)
    };
    let header = open()?;
    let jpeg = header.format() == Some(ImageFormat::Jpeg);
    let (width, height) = header.into_dimensions()?;
    if width > MAX_SOURCE_SIDE || height > MAX_SOURCE_SIDE {
        return Err(ArtError::TooLarge { width, height });
    }
    // The JPEG decoder fills a cut file with grey instead of failing, so the end marker is
    // checked here. Zero padding after it passes; any other trailing bytes (rare) count as cut.
    let end = bytes.iter().rposition(|b| *b != 0).map_or(0, |i| i + 1);
    if jpeg && !bytes[..end].ends_with(&[0xff, 0xd9]) {
        return Err(ArtError::Truncated);
    }
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_SOURCE_SIDE);
    limits.max_image_height = Some(MAX_SOURCE_SIDE);
    limits.max_alloc = Some(MAX_ALLOC);
    let mut reader = open()?;
    reader.limits(limits);
    let rgb = reader.decode()?.into_rgb8();
    let (width, height) = rgb.dimensions();
    RgbImage::new(width, height, rgb.into_raw()).ok_or(ArtError::Empty)
}

/// Everything the screen shows of one cover at `sides`; None, logged, shows the missing state.
pub fn prepare(bytes: &[u8], sides: CoverSides) -> Option<CoverPixels> {
    let source = decode(bytes)
        .inspect_err(|e| tracing::warn!("cover art: {e}"))
        .ok()?;
    let set = derive_owned(source, sides.cover, sides.card, sides.viewport)?;
    Some(CoverPixels::from(&set))
}

pub type Prepare = Box<dyn Fn(&[u8], CoverSides) -> Option<CoverPixels> + Send>;
pub type Deliver = Box<dyn Fn(Option<CoverPixels>) + Send + Sync>;

/// One worker and a single slot: a newer cover replaces a waiting one, and a result whose cover
/// was replaced while it was prepared is dropped, so the work never queues up.
pub struct ArtThread {
    shared: Arc<Shared>,
    worker: Option<JoinHandle<()>>,
}

struct Shared {
    slot: Mutex<Slot>,
    wake: Condvar,
    deliver: Deliver,
}

#[derive(Default)]
struct Slot {
    /// Bumped by every change that makes a result in progress stale.
    generation: u64,
    current: Option<(CoverRef, Arc<Vec<u8>>)>,
    sides: Option<CoverSides>,
    pending: bool,
    closed: bool,
}

impl ArtThread {
    pub fn spawn(prepare: Prepare, deliver: Deliver) -> std::io::Result<Self> {
        let shared = Arc::new(Shared {
            slot: Mutex::default(),
            wake: Condvar::new(),
            deliver,
        });
        let worker = std::thread::Builder::new()
            .name("melosik-art".into())
            .spawn({
                let shared = shared.clone();
                move || {
                    if let Err(e) = melosik_linux::system::set_nice(NICE) {
                        tracing::debug!("art thread: nice {NICE}: {e}");
                    }
                    run(&shared, &prepare);
                }
            })?;
        Ok(Self {
            shared,
            worker: Some(worker),
        })
    }

    /// The cover of the current track. The same cover again is ignored: one blur per track.
    pub fn request(&self, images: CoverImages) {
        let mut slot = self.shared.lock();
        if slot
            .current
            .as_ref()
            .is_some_and(|(key, _)| *key == images.cover)
        {
            return;
        }
        slot.generation += 1;
        slot.current = Some((images.cover, Arc::new(images.bytes)));
        slot.pending = true;
        self.shared.wake.notify_one();
    }

    /// The track has no cover: the missing state, at once.
    pub fn clear(&self) {
        let mut slot = self.shared.lock();
        if slot.current.take().is_some() {
            slot.generation += 1;
            slot.pending = false;
            (self.shared.deliver)(None);
        }
    }

    /// The scale changed: the current cover is prepared again at the new sizes.
    pub fn resize(&self, sides: CoverSides) {
        let mut slot = self.shared.lock();
        if slot.sides == Some(sides) {
            return;
        }
        slot.sides = Some(sides);
        if slot.current.is_some() {
            slot.generation += 1;
            slot.pending = true;
            self.shared.wake.notify_one();
        }
    }
}

impl Drop for ArtThread {
    fn drop(&mut self) {
        self.shared.lock().closed = true;
        self.shared.wake.notify_one();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, Slot> {
        self.slot.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn run(shared: &Shared, prepare: &Prepare) {
    let mut slot = shared.lock();
    loop {
        if slot.closed {
            return;
        }
        let job = match (&slot.current, slot.sides) {
            (Some((_, bytes)), Some(sides)) if slot.pending => {
                Some((slot.generation, bytes.clone(), sides))
            }
            _ => None,
        };
        let Some((generation, bytes, sides)) = job else {
            slot = shared
                .wake
                .wait(slot)
                .unwrap_or_else(PoisonError::into_inner);
            continue;
        };
        slot.pending = false;
        drop(slot);
        let pixels = prepare(&bytes, sides);
        drop(bytes);
        slot = shared.lock();
        // Delivered under the lock, so a clear or a newer request cannot slip in between the
        // check and the post and be overwritten by this stale result.
        if slot.generation == generation {
            (shared.deliver)(pixels);
        }
    }
}

#[cfg(test)]
mod tests;
