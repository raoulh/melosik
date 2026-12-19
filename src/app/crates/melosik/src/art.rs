//! Cover art thread: decodes, resizes, blurs and darkens a cover away from the UI thread, which
//! only swaps the finished pixel buffers. Memory bounds: docs/software/ui.md, "Art thread".

use std::io::Cursor;
use std::panic::{self, AssertUnwindSafe};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;

use image::{ImageError, ImageFormat, ImageReader, Limits};
use melosik_core::{CoverImages, CoverRef};
use melosik_ui::art::{MAX_SOURCE_SIDE, RgbImage, derive_owned};
use melosik_ui::{CoverPixels, CoverSides};

/// The decoder's own allocations for one cover: a 2048² RGBA image. A 16-bit PNG that large is
/// refused rather than decoded at twice the size.
const MAX_ALLOC: u64 = MAX_SOURCE_SIDE as u64 * MAX_SOURCE_SIDE as u64 * 4;

const MIB: u64 = 1 << 20;

/// The peak heap of one cover, documented in ui.md and held by `tests/art_memory.rs`.
const PEAK_BOUND: u64 = 32 * MIB;

/// What a progressive JPEG decode may cost by `progressive_cost`; the rest of the bound covers
/// the decoder's small buffers, measured at about 0.1 MiB.
const PROGRESSIVE_BUDGET: u64 = PEAK_BOUND - MIB;

/// Below the io and audio threads: a cover may wait, a sound gap or a stalled socket may not.
const NICE: i32 = 10;

#[derive(Debug, thiserror::Error)]
pub enum ArtError {
    #[error("{width}×{height} is over {MAX_SOURCE_SIDE} px on a side")]
    TooLarge { width: u32, height: u32 },
    #[error("progressive {width}×{height}, {components} components: over the memory bound")]
    TooCostly {
        width: u32,
        height: u32,
        components: usize,
    },
    #[error("unreadable: {0}")]
    Unreadable(#[from] ImageError),
    #[error("JPEG cut short: no end marker")]
    Truncated,
    #[error("JPEG without a frame header")]
    NoFrame,
    #[error("empty image")]
    Empty,
}

/// Decodes JPEG or PNG to RGB. The size is read from the header first, so an oversized cover
/// costs no pixel allocation.
pub fn decode(bytes: &[u8]) -> Result<RgbImage, ArtError> {
    // The header pass gets the same allocation cap: a PNG inflates its ICC profile there.
    let mut limits = Limits::default();
    limits.max_alloc = Some(MAX_ALLOC);
    let open = |limits: &Limits| {
        let mut reader = ImageReader::new(Cursor::new(bytes))
            .with_guessed_format()
            .map_err(ImageError::IoError)?;
        reader.limits(limits.clone());
        Ok::<_, ArtError>(reader)
    };
    let header = open(&limits)?;
    let jpeg = header.format() == Some(ImageFormat::Jpeg);
    let (width, height) = header.into_dimensions()?;
    if width > MAX_SOURCE_SIDE || height > MAX_SOURCE_SIDE {
        return Err(ArtError::TooLarge { width, height });
    }
    if jpeg {
        check_jpeg(bytes)?;
    }
    limits.max_image_width = Some(MAX_SOURCE_SIDE);
    limits.max_image_height = Some(MAX_SOURCE_SIDE);
    let rgb = open(&limits)?.decode()?.into_rgb8();
    let (width, height) = rgb.dimensions();
    RgbImage::new(width, height, rgb.into_raw()).ok_or(ArtError::Empty)
}

fn check_jpeg(bytes: &[u8]) -> Result<(), ArtError> {
    // The JPEG decoder fills a cut file with grey instead of failing, so the end marker is
    // checked here. Zero padding after it passes; any other trailing bytes (rare) count as cut.
    let end = bytes.iter().rposition(|b| *b != 0).map_or(0, |i| i + 1);
    if !bytes[..end].ends_with(&[0xff, 0xd9]) {
        return Err(ArtError::Truncated);
    }
    let frame = jpeg_frame(bytes).ok_or(ArtError::NoFrame)?;
    if frame.progressive && progressive_cost(&frame) + bytes.len() as u64 > PROGRESSIVE_BUDGET {
        return Err(ArtError::TooCostly {
            width: frame.width,
            height: frame.height,
            components: frame.sampling.len(),
        });
    }
    Ok(())
}

/// The start-of-frame header of a JPEG.
#[derive(Debug, PartialEq)]
struct Frame {
    progressive: bool,
    width: u32,
    height: u32,
    /// Horizontal and vertical sampling factors, one pair per component.
    sampling: Vec<(u8, u8)>,
}

/// The first frame header before the scan data; None if there is none.
fn jpeg_frame(bytes: &[u8]) -> Option<Frame> {
    let mut at = 2;
    loop {
        // Like the decoder, skip stray bytes and fill bytes up to the next marker.
        while *bytes.get(at)? != 0xff {
            at += 1;
        }
        while *bytes.get(at)? == 0xff {
            at += 1;
        }
        let marker = *bytes.get(at)?;
        at += 1;
        if matches!(marker, 0x01 | 0xd0..=0xd7) {
            continue;
        }
        if marker == 0xda {
            return None;
        }
        let length = usize::from(u16::from_be_bytes([*bytes.get(at)?, *bytes.get(at + 1)?]));
        let segment = bytes.get(at + 2..at + length.max(2))?;
        // SOF0 to SOF15, except DHT, JPG and DAC which share the range.
        if matches!(marker, 0xc0..=0xcf) && !matches!(marker, 0xc4 | 0xc8 | 0xcc) {
            let [_, h1, h0, w1, w0, n, components @ ..] = segment else {
                return None;
            };
            let sampling = components
                .as_chunks::<3>()
                .0
                .iter()
                .take(usize::from(*n))
                .map(|[_, factors, _]| (factors >> 4, factors & 0x0f))
                .collect();
            return Some(Frame {
                progressive: matches!(marker, 0xc2 | 0xc6 | 0xca | 0xce),
                width: u32::from(u16::from_be_bytes([*w1, *w0])),
                height: u32::from(u16::from_be_bytes([*h1, *h0])),
                sampling,
            });
        }
        at += length.max(2);
    }
}

/// Bytes a progressive decode holds at its peak: the decoder keeps the 16-bit coefficients of
/// every component for the whole image until the last scan, then writes the RGB output while
/// they are still alive. Same MCU padding as the decoder; a single component is not subsampled.
fn progressive_cost(frame: &Frame) -> u64 {
    let factor = |f: u8| u64::from(f.max(1));
    let single = frame.sampling.len() == 1;
    let sampling = |&(h, v): &(u8, u8)| {
        if single {
            (1, 1)
        } else {
            (factor(h), factor(v))
        }
    };
    let h_max = frame
        .sampling
        .iter()
        .map(|s| sampling(s).0)
        .max()
        .unwrap_or(1);
    let v_max = frame
        .sampling
        .iter()
        .map(|s| sampling(s).1)
        .max()
        .unwrap_or(1);
    let mcus_x = u64::from(frame.width).div_ceil(8 * h_max);
    let mcus_y = u64::from(frame.height).div_ceil(8 * v_max);
    let coefficients: u64 = frame
        .sampling
        .iter()
        .map(|s| {
            let (h, v) = sampling(s);
            mcus_x * mcus_y * 64 * h * v * 2
        })
        .sum();
    coefficients + u64::from(frame.width) * u64::from(frame.height) * 3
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

/// The worker's owner: dropping it stops the worker and waits for the cover in progress, so it
/// must be dropped on neither the UI nor the audio thread. The covers go through `ArtHandle`s.
pub struct ArtThread {
    shared: Arc<Shared>,
    worker: Option<JoinHandle<()>>,
}

/// One worker and a single slot: a newer cover replaces a waiting one, and a result whose cover
/// was replaced while it was prepared is dropped, so the work never queues up. A call never
/// waits for a preparation, only for a delivery in progress.
#[derive(Clone)]
pub struct ArtHandle {
    shared: Arc<Shared>,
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
                        tracing::warn!("art thread: nice {NICE}: {e}");
                    }
                    run(&shared, &prepare);
                }
            })?;
        Ok(Self {
            shared,
            worker: Some(worker),
        })
    }

    pub fn handle(&self) -> ArtHandle {
        ArtHandle {
            shared: self.shared.clone(),
        }
    }
}

impl ArtHandle {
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
        // A decoder bug on a hostile file must not end the thread: later covers still show.
        // The slot lock is not held here, so nothing is left half updated.
        let pixels = panic::catch_unwind(AssertUnwindSafe(|| prepare(&bytes, sides)))
            .unwrap_or_else(|_| {
                tracing::warn!("cover art: the preparation panicked; shown as missing");
                None
            });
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
