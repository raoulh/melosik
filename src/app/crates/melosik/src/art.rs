//! Cover art thread: decodes, resizes, blurs and darkens a cover away from the UI thread, which
//! only swaps the finished pixel buffers. Memory bounds: docs/software/ui.md, "Art thread".

use std::io::Cursor;
use std::panic::{self, AssertUnwindSafe};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, Weak};
use std::thread::JoinHandle;
use std::time::Instant;

use image::codecs::png::PngDecoder;
use image::{DynamicImage, ImageDecoder, ImageError, ImageFormat, ImageReader, Limits};
use melosik_core::{CoverImages, CoverRef};
use melosik_ui::art::{MAX_SOURCE_SIDE, RgbImage, derive_owned};
use melosik_ui::{CoverPixels, CoverSides};
use slint::{Rgb8Pixel, SharedPixelBuffer};
use tokio::sync::watch;
use zune_jpeg::SampleRatios;
use zune_jpeg::zune_core::bytestream::ZCursor;
use zune_jpeg::zune_core::options::DecoderOptions;

pub use turn::Rank;
use turn::Turn;

pub(crate) mod turn;

/// The decoder's own allocations for one cover: a 2048² RGBA image. A 16-bit PNG that large is
/// refused rather than decoded at twice the size.
const MAX_ALLOC: u64 = MAX_SOURCE_SIDE as u64 * MAX_SOURCE_SIDE as u64 * 4;

const MIB: u64 = 1 << 20;

/// What the PNG decoder may allocate for itself, outside the pixels: it charges its metadata
/// chunks (ICC profile, text, EXIF) to the limits it is built with, and keeps the profile alive
/// next to the pixels. A profile that inflates past this is dropped, which costs nothing here:
/// covers are shown without colour management.
const HEADER_ALLOC: u64 = 2 * MIB;

/// The peak heap of one cover, documented in ui.md and held by `tests/art_memory.rs`.
const PEAK_BOUND: u64 = 32 * MIB;

/// What a JPEG decode may cost by `decode_cost`; the rest of the bound covers the decoder's
/// small buffers, measured at about 0.1 MiB.
const JPEG_BUDGET: u64 = PEAK_BOUND - MIB;

/// What the JPEG decoder keeps of one APP segment besides its bytes: a record in a vector that
/// doubles, and the headers of its allocations.
const SEGMENT_OVERHEAD: u64 = 128;

/// Below the io and audio threads: a cover may wait, a sound gap or a stalled socket may not.
const NICE: i32 = 10;

#[derive(Debug, thiserror::Error)]
pub enum ArtError {
    #[error("{width}×{height} is over {MAX_SOURCE_SIDE} px on a side")]
    TooLarge { width: u32, height: u32 },
    #[error("{width}×{height}, {components} components: decoding it goes over the memory bound")]
    TooCostly {
        width: u32,
        height: u32,
        components: usize,
    },
    #[error("unreadable: {0}")]
    Unreadable(#[from] ImageError),
    #[error("JPEG cut short: no end marker")]
    Truncated,
    #[error("PNG cut short: no end chunk")]
    PngTruncated,
    #[error("JPEG without a frame header")]
    NoFrame,
    #[error("JPEG coding process 0xFF{0:02X} not supported")]
    Unsupported(u8),
    #[error("JPEG headers read differently by the decoder")]
    Mismatch,
    #[error("empty image")]
    Empty,
}

/// Decodes JPEG or PNG to RGB. The size is read from the header first, so an oversized cover
/// costs no pixel allocation.
pub fn decode(bytes: &[u8]) -> Result<RgbImage, ArtError> {
    let mut limits = Limits::default();
    limits.max_alloc = Some(HEADER_ALLOC);
    let open = |limits: &Limits| {
        let mut reader = ImageReader::new(Cursor::new(bytes))
            .with_guessed_format()
            .map_err(ImageError::IoError)?;
        reader.limits(limits.clone());
        Ok::<_, ArtError>(reader)
    };
    let jpeg = checked_header(open(&limits)?, bytes)?;
    let mut pixels = limits.clone();
    pixels.max_alloc = Some(MAX_ALLOC);
    pixels.max_image_width = Some(MAX_SOURCE_SIDE);
    pixels.max_image_height = Some(MAX_SOURCE_SIDE);
    let image = if jpeg {
        open(&pixels)?.decode()?
    } else {
        // `ImageReader` would give the PNG decoder the pixel budget as its own; `set_limits`
        // only raises the pixel budget, the decoder keeps the one it was built with.
        let mut decoder = PngDecoder::with_limits(Cursor::new(bytes), limits)?;
        pixels.reserve(decoder.total_bytes())?;
        decoder.set_limits(pixels)?;
        DynamicImage::from_decoder(decoder)?
    };
    let rgb = image.into_rgb8();
    let (width, height) = rgb.dimensions();
    RgbImage::new(width, height, rgb.into_raw()).ok_or(ArtError::Empty)
}

/// Whether a cached cover would decode, from its header and markers only: the cache reads
/// it on the io thread, where a full decode would hold the single core.
pub fn readable(bytes: &[u8]) -> bool {
    let mut limits = Limits::default();
    limits.max_alloc = Some(HEADER_ALLOC);
    let Ok(mut reader) = ImageReader::new(Cursor::new(bytes)).with_guessed_format() else {
        return false;
    };
    reader.limits(limits);
    checked_header(reader, bytes).is_ok()
}

/// Returns whether the source is a JPEG.
fn checked_header(header: ImageReader<Cursor<&[u8]>>, bytes: &[u8]) -> Result<bool, ArtError> {
    // image copies a whole JPEG to give its size: `check_jpeg` reads it in place.
    if header.format() == Some(ImageFormat::Jpeg) {
        check_jpeg(bytes)?;
        return Ok(true);
    }
    let (width, height) = header.into_dimensions()?;
    check_side(width, height)?;
    check_png(bytes)?;
    Ok(false)
}

fn check_side(width: u32, height: u32) -> Result<(), ArtError> {
    if width > MAX_SOURCE_SIDE || height > MAX_SOURCE_SIDE {
        return Err(ArtError::TooLarge { width, height });
    }
    Ok(())
}

/// A PNG cut after its header still gives its size; the chunk walk finds the cut without
/// inflating anything.
fn check_png(bytes: &[u8]) -> Result<(), ArtError> {
    let mut at = 8usize;
    while let Some(head) = bytes.get(at..at + 8) {
        let length = u32::from_be_bytes([head[0], head[1], head[2], head[3]]) as usize;
        let Some(end) = length.checked_add(12).and_then(|n| n.checked_add(at)) else {
            break;
        };
        if end > bytes.len() {
            break;
        }
        if &head[4..] == b"IEND" {
            return Ok(());
        }
        at = end;
    }
    Err(ArtError::PngTruncated)
}

fn check_jpeg(bytes: &[u8]) -> Result<(), ArtError> {
    // The JPEG decoder fills a cut file with grey instead of failing, so the end marker is
    // checked here. Zero padding after it passes; any other trailing bytes (rare) count as cut.
    let end = bytes.iter().rposition(|b| *b != 0).map_or(0, |i| i + 1);
    if !bytes[..end].ends_with(&[0xff, 0xd9]) {
        return Err(ArtError::Truncated);
    }
    let frame = jpeg_frame(bytes)?;
    check_side(frame.width, frame.height)?;
    // Before the decoder reads the headers: it copies the metadata segments as it goes.
    if decode_cost(&frame, bytes.len()) > JPEG_BUDGET {
        return Err(ArtError::TooCostly {
            width: frame.width,
            height: frame.height,
            components: frame.sampling.len(),
        });
    }
    if decoder_frame(bytes) != Some(frame.summary()) {
        return Err(ArtError::Mismatch);
    }
    Ok(())
}

/// The start-of-frame header of a JPEG, what its first scan holds, and what its metadata costs.
#[derive(Debug, PartialEq)]
struct Frame {
    progressive: bool,
    /// The first scan lacks some components: a baseline decoder then keeps the coefficients
    /// of the whole image, as for a progressive one, until the other scans come.
    partial_first_scan: bool,
    width: u32,
    height: u32,
    /// Horizontal and vertical sampling factors, one pair per component.
    sampling: Vec<(u8, u8)>,
    /// Bytes the decoder may copy out of the input, see `kept_segment`.
    copied: u64,
}

/// Width, height, components, progressive and the largest sampling factors.
type Summary = (u32, u32, usize, bool, (usize, usize));

impl Frame {
    fn summary(&self) -> Summary {
        let largest = |factor: fn(&(u8, u8)) -> u8| {
            self.sampling
                .iter()
                .map(|s| usize::from(factor(s).max(1)))
                .max()
                .unwrap_or(1)
        };
        (
            self.width,
            self.height,
            self.sampling.len(),
            self.progressive,
            (largest(|s| s.0), largest(|s| s.1)),
        )
    }
}

/// The frame as the JPEG decoder reads it, with image's options. Its header walk and
/// `jpeg_frame` must agree: a segment the two skip differently would show the cost check a
/// dummy frame. It gives neither the sampling factors of each component, only the largest,
/// nor the number of components in the first scan: those come from `jpeg_frame` alone.
fn decoder_frame(bytes: &[u8]) -> Option<Summary> {
    let options = DecoderOptions::default()
        .set_strict_mode(false)
        .set_max_width(usize::MAX)
        .set_max_height(usize::MAX);
    let mut decoder = zune_jpeg::JpegDecoder::new_with_options(ZCursor::new(bytes), options);
    decoder.decode_headers().ok()?;
    let info = decoder.info()?;
    let largest = match info.sample_ratio {
        SampleRatios::None => (1, 1),
        SampleRatios::H => (2, 1),
        SampleRatios::V => (1, 2),
        SampleRatios::HV => (2, 2),
        SampleRatios::Generic(h, v) => (h, v),
    };
    Some((
        u32::from(info.width),
        u32::from(info.height),
        usize::from(info.components),
        info.sof.is_progressive(),
        largest,
    ))
}

/// The frame header and the first scan header, found by the same walk as the JPEG decoder: a
/// marker is any byte but 0x00 and 0xFF that follows 0xFF, and every segment it does not
/// stop on is skipped by its length, restart markers included. Two walks that disagree would
/// let a dummy segment hide the real frame from the cost check.
fn jpeg_frame(bytes: &[u8]) -> Result<Frame, ArtError> {
    let byte = |at: usize| bytes.get(at).copied().ok_or(ArtError::NoFrame);
    let mut at = 2;
    let mut last = 0;
    let mut frame: Option<Frame> = None;
    let mut copied = 0;
    loop {
        let marker = byte(at)?;
        at += 1;
        let previous = std::mem::replace(&mut last, marker);
        if previous != 0xff || matches!(marker, 0x00 | 0xff) {
            continue;
        }
        match marker {
            // The decoder refuses a second frame.
            0xc0..=0xc2 if frame.is_some() => return Err(ArtError::NoFrame),
            0xc0..=0xc2 => {}
            // The other start-of-frame markers: coding processes the decoder does not have.
            0xc3 | 0xc5..=0xc7 | 0xc9..=0xcb | 0xcd..=0xcf => {
                return Err(ArtError::Unsupported(marker));
            }
            0xda if frame.is_some() => {}
            // Scan, end, DAC and DNL: the decoder stops or fails on them before any frame.
            0xcc | 0xd9 | 0xda | 0xdc => return Err(ArtError::NoFrame),
            _ => {}
        }
        let length = usize::from(u16::from_be_bytes([byte(at)?, byte(at + 1)?]));
        // The decoder reads 5 bytes of any APP0 segment longer than 5: one of length 6 would
        // leave its walk a byte past this one.
        if length < 2 || (marker == 0xe0 && length == 6) {
            return Err(ArtError::NoFrame);
        }
        let segment = bytes.get(at + 2..at + length).ok_or(ArtError::NoFrame)?;
        at += length;
        if let 0xe0..=0xef = marker {
            copied += kept_segment(marker, length);
        }
        match (marker, frame.take()) {
            (0xc0..=0xc2, _) => {
                let [_, h1, h0, w1, w0, n, components @ ..] = segment else {
                    return Err(ArtError::NoFrame);
                };
                let sampling = components
                    .as_chunks::<3>()
                    .0
                    .iter()
                    .take(usize::from(*n))
                    .map(|[_, factors, _]| (factors >> 4, factors & 0x0f))
                    .collect();
                frame = Some(Frame {
                    progressive: marker == 0xc2,
                    partial_first_scan: false,
                    width: u32::from(u16::from_be_bytes([*w1, *w0])),
                    height: u32::from(u16::from_be_bytes([*h1, *h0])),
                    sampling,
                    copied: 0,
                });
            }
            (0xda, Some(mut found)) => {
                let scanned = *segment.first().ok_or(ArtError::NoFrame)?;
                found.partial_first_scan = usize::from(scanned) != found.sampling.len();
                found.copied = copied + kept_after_scan(&bytes[at..]);
                return Ok(found);
            }
            (_, found) => frame = found,
        }
    }
}

/// What an APP segment may leave in the decoder, under no allocation limit: a copy of its bytes,
/// and a second one for APP1, whose extended XMP is joined while its parts are still held.
fn kept_segment(marker: u8, length: usize) -> u64 {
    let copies = if marker == 0xe1 { 2 } else { 1 };
    copies * length as u64 + SEGMENT_OVERHEAD
}

/// The same for the segments between two scans, which the decoder copies too but never joins.
/// Coded data has no APP marker, so counting the marker bytes finds every segment without
/// following the scans.
fn kept_after_scan(rest: &[u8]) -> u64 {
    let segments = rest
        .windows(2)
        .filter(|pair| pair[0] == 0xff && pair[1] & 0xf0 == 0xe0)
        .count();
    if segments == 0 {
        return 0;
    }
    rest.len() as u64 + segments as u64 * SEGMENT_OVERHEAD
}

/// Bytes a decode holds at its peak: the decoder's copy of the input, what it copies again out
/// of it, and the RGB output with, for a progressive or partial first scan, the coefficients of
/// the whole image.
fn decode_cost(frame: &Frame, input: usize) -> u64 {
    let image = if frame.progressive || frame.partial_first_scan {
        coefficient_cost(frame)
    } else {
        rgb_len(frame)
    };
    input as u64 + frame.copied + image
}

fn rgb_len(frame: &Frame) -> u64 {
    u64::from(frame.width) * u64::from(frame.height) * 3
}

/// Coefficients and pixels of a progressive or partial-first-scan decode: the decoder keeps the
/// 16-bit coefficients of every component for the whole image until the last scan, then writes
/// the RGB output while they are still alive. Same MCU padding as the decoder; a single
/// component is not subsampled.
fn coefficient_cost(frame: &Frame) -> u64 {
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
    coefficients + rgb_len(frame)
}

/// Shared by the covers and the thumbnails.
pub(crate) static TURN: Turn = Turn::new();

/// Everything the screen shows of one cover at `sides`; None, logged, shows the missing state.
/// `wanted` is asked once the turn is there, which may come long after the call: None too when
/// the cover was given up meanwhile.
pub fn prepare(
    bytes: &[u8],
    sides: CoverSides,
    rank: Rank,
    wanted: &dyn Fn() -> bool,
) -> Option<CoverPixels> {
    let _turn = TURN.take(rank);
    if !wanted() {
        return None;
    }
    let source = decode(bytes)
        .inspect_err(|e| tracing::warn!("cover art: {e}"))
        .ok()?;
    let set = derive_owned(source, sides.cover, sides.card, sides.viewport)?;
    Some(CoverPixels::from(&set))
}

pub type Prepare =
    Box<dyn Fn(&[u8], CoverSides, Rank, &dyn Fn() -> bool) -> Option<CoverPixels> + Send>;
pub type Deliver = Box<dyn Fn(Option<CoverPixels>) + Send + Sync>;

/// The worker's owner: dropping it stops the worker and waits for the cover in progress, so it
/// must be dropped neither during the UI event loop nor on the audio thread. The covers go
/// through `ArtHandle`s.
pub struct ArtThread {
    shared: Arc<Shared>,
    worker: Option<JoinHandle<()>>,
}

/// One worker and a single slot: a newer cover replaces a waiting one, and a result whose cover
/// was replaced while it was prepared is dropped, so the work never queues up. A call never
/// waits for a preparation, only for a delivery in progress. The cover of the next track has a
/// place of its own, and never reaches the UI from there.
#[derive(Clone)]
pub struct ArtHandle {
    shared: Arc<Shared>,
}

struct Shared {
    slot: Mutex<Slot>,
    wake: Condvar,
    deliver: Deliver,
    side: watch::Sender<()>,
}

#[derive(Default)]
struct Slot {
    /// Bumped by every change that makes a result in progress stale.
    generation: u64,
    /// The cover, the side it was fetched at, and its bytes.
    current: Option<Current>,
    /// `current` went to the UI, which may have given it up since.
    delivered: bool,
    /// The background last delivered, which the next one is mixed from.
    backdrop: Option<SharedPixelBuffer<Rgb8Pixel>>,
    /// The last mixed background, as large as `backdrop`: the next one waits for the UI to let
    /// it go.
    half: Weak<SharedPixelBuffer<Rgb8Pixel>>,
    sides: Option<CoverSides>,
    pending: bool,
    ahead: Option<Ahead>,
    /// The worker holds the file of a next cover, still in `ahead` or given up since.
    preparing_ahead: bool,
    closed: bool,
}

/// The cover of the next track, taken when that very cover is asked for.
struct Ahead {
    cover: CoverRef,
    size: u32,
    /// Until its preparation starts.
    bytes: Option<Arc<Vec<u8>>>,
    ready: Option<CoverPixels>,
}

/// A cover, the side it was asked at and its file.
type Current = (CoverRef, u32, Arc<Vec<u8>>);

enum Job {
    Current(Current),
    Ahead(Arc<Vec<u8>>),
}

impl Slot {
    /// What to prepare next, the current cover first.
    fn job(&mut self) -> Option<(CoverSides, Job)> {
        let sides = self.sides?;
        if std::mem::take(&mut self.pending)
            && let Some(current) = self.current.clone()
        {
            return Some((sides, Job::Current(current)));
        }
        let ahead = self.ahead.as_mut()?;
        let bytes = ahead.bytes.take()?;
        self.preparing_ahead = true;
        Some((sides, Job::Ahead(bytes)))
    }
}

impl Ahead {
    fn is(&self, cover: &CoverRef, size: u32) -> bool {
        self.cover == *cover && self.size == size
    }
}

impl ArtThread {
    pub fn spawn(prepare: Prepare, deliver: Deliver) -> std::io::Result<Self> {
        let shared = Arc::new(Shared {
            slot: Mutex::default(),
            wake: Condvar::new(),
            deliver,
            side: watch::channel(()).0,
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

/// Asked before the first layout gives the real side: the art thread scales it down.
pub const FIRST_COVER_SIDE: u32 = 720;

impl ArtHandle {
    /// Side to ask LMS for; None once the thread is gone, when no cover would be shown.
    pub fn cover_side(&self) -> Option<u32> {
        let slot = self.shared.lock();
        (!slot.closed).then(|| slot.sides.map_or(FIRST_COVER_SIDE, |s| s.cover))
    }

    /// Marked changed when [`ArtHandle::cover_side`] changes.
    pub fn side_changes(&self) -> watch::Receiver<()> {
        self.shared.side.subscribe()
    }

    /// The cover of the current track. The same cover at the same side again is ignored while it
    /// is prepared. Once delivered it is prepared again: asked again, the UI has lost it.
    pub fn request(&self, images: CoverImages) {
        let mut slot = self.shared.lock();
        let in_hand = !slot.delivered
            && slot
                .current
                .as_ref()
                .is_some_and(|(key, size, _)| *key == images.cover && *size == images.size);
        if slot.closed || in_hand {
            return;
        }
        // One whose preparation has not started brings nothing but a second copy of the file.
        slot.ahead
            .take_if(|a| a.bytes.is_some() || !a.is(&images.cover, images.size));
        slot.generation += 1;
        slot.current = Some((images.cover, images.size, Arc::new(images.bytes)));
        slot.delivered = false;
        slot.pending = true;
        let behind = slot.preparing_ahead;
        self.shared.wake.notify_one();
        drop(slot);
        if behind {
            TURN.hurry();
        }
    }

    /// The cover of the next track, prepared once nothing else is asked, then kept for
    /// [`ArtHandle::request`]. It replaces the one kept before. Ignored while another cover is
    /// prepared: a third file here would break the memory bound of docs/software/ui.md.
    pub fn ahead(&self, images: CoverImages) {
        let mut slot = self.shared.lock();
        let in_hand = slot
            .ahead
            .as_ref()
            .is_some_and(|a| a.is(&images.cover, images.size));
        let busy = slot.preparing_ahead || (slot.current.is_some() && !slot.delivered);
        if slot.closed || in_hand || busy {
            return;
        }
        slot.ahead = Some(Ahead {
            cover: images.cover,
            size: images.size,
            bytes: Some(Arc::new(images.bytes)),
            ready: None,
        });
        self.shared.wake.notify_one();
    }

    /// The track has no cover: the missing state, at once.
    pub fn clear(&self) {
        let mut slot = self.shared.lock();
        slot.ahead = None;
        if slot.current.take().is_some() {
            slot.generation += 1;
            slot.pending = false;
            slot.backdrop = None;
            (self.shared.deliver)(None);
        }
    }

    /// The scale changed: the current cover is prepared again at the new sizes.
    pub fn resize(&self, sides: CoverSides) {
        let mut slot = self.shared.lock();
        if slot.sides == Some(sides) {
            return;
        }
        let side = |s: Option<CoverSides>| s.map_or(FIRST_COVER_SIDE, |s| s.cover);
        let asked = side(slot.sides);
        slot.sides = Some(sides);
        slot.ahead = None;
        // The cover in hand is prepared again at once, so it stays shown until the one fetched
        // at the new side replaces it.
        if slot.current.is_some() {
            slot.generation += 1;
            slot.delivered = false;
            slot.pending = true;
            self.shared.wake.notify_one();
        }
        if side(slot.sides) != asked {
            self.shared.side.send_replace(());
        }
    }
}

impl Drop for ArtThread {
    fn drop(&mut self) {
        let mut slot = self.shared.lock();
        slot.closed = true;
        // Nothing is shown any more: a cover finishing now would stay parked in the UI.
        slot.generation += 1;
        // Handles may outlive the worker: they must not keep the encoded bytes.
        slot.current = None;
        slot.ahead = None;
        drop(slot);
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
    while !slot.closed {
        slot = match slot.job() {
            Some((sides, Job::Current(current))) => show(shared, prepare, slot, sides, current),
            Some((sides, Job::Ahead(bytes))) => {
                drop(slot);
                make_ready(shared, prepare, sides, bytes)
            }
            None => shared
                .wake
                .wait(slot)
                .unwrap_or_else(PoisonError::into_inner),
        };
    }
}

/// Prepares the current cover, unless it was ahead of its track, and hands it over.
fn show<'a>(
    shared: &'a Shared,
    prepare: &Prepare,
    mut slot: MutexGuard<'a, Slot>,
    sides: CoverSides,
    (cover, size, bytes): Current,
) -> MutexGuard<'a, Slot> {
    let ready = slot
        .ahead
        .take_if(|a| a.is(&cover, size))
        .and_then(|a| a.ready);
    let (generation, before) = (slot.generation, slot.backdrop.clone());
    let mixable = slot.half.strong_count() == 0;
    drop(slot);
    let pixels = guarded(bytes.len(), || {
        ready
            .or_else(|| prepare(&bytes, sides, Rank::Cover, &|| true))
            .map(|covers| if mixable { covers.over(before) } else { covers })
    });
    drop(bytes);
    let mut slot = shared.lock();
    // Delivered under the lock, so a clear or a newer request cannot slip in between the
    // check and the post and be overwritten by this stale result.
    if slot.generation == generation {
        slot.delivered = true;
        slot.backdrop = pixels.as_ref().map(|p| p.backdrop.clone());
        if let Some(blend) = pixels.as_ref().and_then(|p| p.blend.as_ref()) {
            slot.half = Arc::downgrade(&blend.half);
        }
        let pixels = pixels.map(|p| CoverPixels {
            of: Some(cover),
            ..p
        });
        (shared.deliver)(pixels);
    }
    slot
}

/// Prepares the cover of the next track. One that fails is forgotten: it is tried again, and
/// shown as missing, when its track starts.
fn make_ready<'a>(
    shared: &'a Shared,
    prepare: &Prepare,
    sides: CoverSides,
    bytes: Arc<Vec<u8>>,
) -> MutexGuard<'a, Slot> {
    // Given up, or the worker stops.
    let wanted = || shared.lock().ahead.is_some();
    let ready = guarded(bytes.len(), || prepare(&bytes, sides, Rank::Ahead, &wanted));
    drop(bytes);
    let mut slot = shared.lock();
    slot.preparing_ahead = false;
    // Still there, it is this one: no other is taken in the meantime.
    if let Some(ahead) = slot.ahead.take() {
        slot.ahead = ready.is_some().then_some(Ahead { ready, ..ahead });
    }
    slot
}

/// A decoder bug on a hostile file must not end the thread: later covers still show. The slot
/// lock is not held here, so nothing is left half updated.
fn guarded(bytes: usize, work: impl FnOnce() -> Option<CoverPixels>) -> Option<CoverPixels> {
    let started = Instant::now();
    let pixels = panic::catch_unwind(AssertUnwindSafe(work)).unwrap_or_else(|_| {
        tracing::warn!("cover art: the preparation panicked; shown as missing");
        None
    });
    tracing::debug!(
        elapsed_ms = started.elapsed().as_millis(),
        bytes,
        shown = pixels.is_some(),
        "cover art: prepared"
    );
    pixels
}

#[cfg(test)]
mod tests;
