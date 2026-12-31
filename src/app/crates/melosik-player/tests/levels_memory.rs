//! Peak heap of computing the levels of a track. Alone in its binary: the allocator counts
//! every thread.
#![allow(unsafe_code)]
#![allow(clippy::unwrap_used)]

use std::alloc::{GlobalAlloc, Layout, System};
use std::io::Read;
use std::sync::atomic::AtomicUsize;
use std::sync::atomic::Ordering::Relaxed;
use std::time::Duration;

use melosik_player::track_levels;

static LIVE: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);

struct Counting;

fn grew(by: usize) {
    let live = LIVE.fetch_add(by, Relaxed) + by;
    PEAK.fetch_max(live, Relaxed);
}

// SAFETY: every call is forwarded unchanged to the system allocator; only sizes are counted.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: same contract as the caller's.
        let ptr = unsafe { System.alloc(layout) };
        if !ptr.is_null() {
            grew(layout.size());
        }
        ptr
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: same contract as the caller's.
        unsafe { System.dealloc(ptr, layout) };
        LIVE.fetch_sub(layout.size(), Relaxed);
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        // SAFETY: same contract as the caller's.
        let moved = unsafe { System.realloc(ptr, layout, new_size) };
        if !moved.is_null() {
            LIVE.fetch_sub(layout.size(), Relaxed);
            grew(new_size);
        }
        moved
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

/// What is left of 1 MiB once the bytes on their way from the network are counted: 64 KiB in
/// the pipe of the analysis, and 64 KiB assumed, not measured, in the HTTP client.
const BOUND: usize = 896 * 1024;
/// The codebooks of a Vorbis stream, unpacked by the decoder: neither encoded bytes nor samples.
const VORBIS_TABLES: usize = 1792 * 1024;
const PICTURE: usize = 3 << 20;
const STEPS: Duration = Duration::from_millis(5120);
/// Same bound with the tables of an MP4 of 90 minutes, and with the largest ones let through.
const LONG_BOUND: usize = 1536 * 1024;
const TABLES_BOUND: usize = 3584 * 1024;
/// No real file has more runs of chunks than chunks: these fill the header alone, in a table
/// that doubles as it grows.
const RUNS: usize = 174_000;
const RUNS_BOUND: usize = 4608 * 1024;
/// Samples of `steps.m4a`.
const SAMPLES: usize = 222;

/// A file in memory, freed only when it is dropped: what a run frees would hide what it takes.
struct File {
    parts: Vec<Vec<u8>>,
    part: usize,
    at: usize,
}

impl File {
    fn new(parts: Vec<Vec<u8>>) -> Self {
        Self {
            parts,
            part: 0,
            at: 0,
        }
    }
}

impl Read for File {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let Some(part) = self.parts.get(self.part) else {
            return Ok(0);
        };
        let n = (&part[self.at..]).read(buf)?;
        self.at += n;
        if self.at == part.len() {
            self.part += 1;
            self.at = 0;
        }
        Ok(n)
    }
}

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(format!(
        "{}/tests/fixtures/{name}",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap()
}

fn be32(n: usize) -> [u8; 4] {
    u32::try_from(n).unwrap().to_be_bytes()
}

/// `steps.flac` with a picture after its first block.
fn flac_picture() -> Vec<u8> {
    const FIRST: usize = 4 + 4 + 34;
    let mut file = fixture("steps.flac");
    let mut picture = be32(PICTURE).to_vec();
    picture[0] = 6;
    picture.resize(4 + PICTURE, 0x55);
    let rest = file.split_off(FIRST);
    file[4] &= 0x7f;
    file.extend(picture);
    file.extend(rest);
    file
}

fn id3_picture(name: &str) -> Vec<u8> {
    let sync_safe = |shift: u32| (PICTURE >> shift) as u8 & 0x7f;
    let mut file = b"ID3\x04\0\0".to_vec();
    file.extend([21, 14, 7, 0].map(sync_safe));
    file.resize(10 + PICTURE, 0x55);
    file.extend(fixture(name));
    file
}

/// The longest run of pages of comments: a picture in base64 is there.
fn ogg_picture(name: &str) -> Vec<u8> {
    let file = fixture(name);
    let page = |at: usize| {
        let count = usize::from(file[at + 26]);
        let lacing = &file[at + 27..at + 27 + count];
        (count, lacing.iter().map(|n| usize::from(*n)).sum::<usize>())
    };
    let (count, body) = page(0);
    let second = 27 + count + body;
    let mut out = file[..second].to_vec();
    // Pages of 255 full segments: the packet runs on into the page of the fixture.
    for i in 0..PICTURE / (255 * 255) {
        let mut head = file[second..second + 27].to_vec();
        head[5] = u8::from(i > 0);
        head[26] = 255;
        out.extend(head);
        out.extend([255; 255]);
        out.extend(vec![0x55; 255 * 255]);
    }
    let start = out.len();
    out.extend(&file[second..]);
    out[start + 5] |= 1;
    out
}

fn mp4_box(name: &[u8; 4], body: &[u8]) -> Vec<u8> {
    [&be32(body.len() + 8), &name[..], body].concat()
}

/// Which tables have an entry for each sample, besides that of the sizes.
#[derive(Clone, Copy, PartialEq)]
enum Tables {
    Sizes,
    Offsets,
    WideOffsets,
    Chunks,
    Runs,
    Times,
}

/// `steps.m4a` with a picture, its audio `times` times, and tables for a track of `samples`
/// samples, which may be more than it has.
fn m4a(times: usize, samples: usize, tables: Tables) -> Vec<u8> {
    fn rebuilt(boxes: &[u8], samples: usize, tables: Tables, audio: usize) -> Vec<u8> {
        let single = matches!(tables, Tables::Sizes | Tables::Runs | Tables::Times);
        let chunks = if single { 1 } else { samples };
        let mut out = Vec::new();
        let mut at = 0;
        while at < boxes.len() {
            let len = u32::from_be_bytes(boxes[at..at + 4].try_into().unwrap()) as usize;
            let name: &[u8; 4] = boxes[at + 4..at + 8].try_into().unwrap();
            let body = &boxes[at + 8..at + len];
            let words = |w: &[usize]| w.iter().flat_map(|n| be32(*n)).collect::<Vec<u8>>();
            let mut name = name;
            let new = match name {
                b"moov" | b"trak" | b"mdia" | b"minf" | b"stbl" => {
                    rebuilt(body, samples, tables, audio)
                }
                b"stts" if tables == Tables::Times => {
                    let mut times = words(&[0, samples]);
                    times.extend(words(&[1, 1024]).repeat(samples));
                    times
                }
                b"stts" => words(&[0, 1, samples, 1024]),
                b"stsc" if tables == Tables::Chunks => {
                    let runs: Vec<usize> = (1..=samples).flat_map(|n| [n, 1, 1]).collect();
                    words(&[&[0, samples], &runs[..]].concat())
                }
                b"stsc" if tables == Tables::Runs => {
                    let after = [2, 1, 1].repeat(RUNS - 1);
                    words(&[&[0, RUNS, 1, samples, 1], &after[..]].concat())
                }
                b"stsc" => words(&[0, 1, 1, samples / chunks, 1]),
                // symphonia reads on from the last sample when a chunk starts before its end.
                b"stco" if tables == Tables::WideOffsets => {
                    name = b"co64";
                    words(&[&[0, chunks], &[0, audio].repeat(chunks)[..]].concat())
                }
                b"stco" => words(&[&[0, chunks], &vec![audio; chunks][..]].concat()),
                b"stsz" => {
                    let mut sizes = words(&[0, 0, samples]);
                    sizes.extend(body[12..].iter().cycle().take(4 * samples));
                    sizes
                }
                b"udta" => mp4_box(b"covr", &vec![0x55; PICTURE]),
                _ => body.to_vec(),
            };
            out.extend(mp4_box(name, &new));
            at += len;
        }
        out
    }
    let file = fixture("steps.m4a");
    let mdat = file.windows(4).position(|w| w == b"mdat").unwrap() - 4;
    let head = rebuilt(&file[..mdat], samples, tables, 0).len();
    let mut out = rebuilt(&file[..mdat], samples, tables, head + 8);
    out.extend(mp4_box(b"mdat", &file[mdat + 8..].repeat(times)));
    out
}

/// Stored frames of 24 bits, 192 kHz stereo, in the largest blocks let through.
fn flac_192(blocks: usize) -> (File, Duration) {
    const BLOCK: usize = 32_768;
    let crc = |bytes: &[u8], bits: u32, poly: u16| {
        let top = 1u16 << (bits - 1);
        let mut crc = bytes.iter().fold(0u16, |crc, b| {
            let mut crc = crc ^ u16::from(*b) << (bits - 8);
            for _ in 0..8 {
                crc = if crc & top == 0 {
                    crc << 1
                } else {
                    crc << 1 ^ poly
                };
            }
            crc
        });
        if bits == 8 {
            crc &= 0xff;
        }
        crc
    };
    let mut head = b"fLaC\x80\0\0\x22".to_vec();
    head.extend(u16::try_from(BLOCK).unwrap().to_be_bytes().repeat(2));
    head.extend([0; 6]);
    // Rate on 20 bits, channels less one on 3, bits less one on 5, samples on 36.
    let info = 192_000u64 << 44 | 1 << 41 | 23 << 36 | (blocks * BLOCK) as u64;
    head.extend(info.to_be_bytes());
    head.extend([0; 16]);
    let mut parts = vec![head];
    let mut noise = 1u32;
    for n in 0..blocks {
        let mut frame = vec![0xff, 0xf8, 0xf3, 0x1c, u8::try_from(n).unwrap()];
        frame.push(crc(&frame, 8, 0x07) as u8);
        for _ in 0..2 {
            frame.extend([2]);
            for _ in 0..BLOCK {
                noise = noise.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                frame.extend(&noise.to_be_bytes()[..3]);
            }
        }
        frame.extend(crc(&frame, 16, 0x8005).to_be_bytes());
        parts.push(frame);
    }
    let length = Duration::from_secs_f64((blocks * BLOCK) as f64 / 192_000.0);
    (File::new(parts), length)
}

/// Two seconds of 24 bits, 192 kHz stereo, behind a picture.
fn wav_picture() -> (File, Duration) {
    const SECOND: usize = 192_000 * 6;
    let le32 = |n: usize| u32::try_from(n).unwrap().to_le_bytes();
    let mut head = b"RIFF".to_vec();
    head.extend(le32(4 + 24 + 8 + PICTURE + 8 + 2 * SECOND));
    head.extend(b"WAVEfmt \x10\0\0\0\x01\0\x02\0");
    head.extend(le32(192_000));
    head.extend(le32(SECOND));
    head.extend(b"\x06\0\x18\0LIST");
    head.extend(le32(PICTURE));
    head.resize(head.len() + PICTURE, 0x55);
    head.extend(b"data");
    head.extend(le32(2 * SECOND));
    let audio = vec![0x15; 2 * SECOND];
    (File::new(vec![head, audio]), Duration::from_secs(2))
}

#[test]
fn levels_stay_in_their_bound_whatever_the_track() {
    let whole = |bytes: Vec<u8>| (File::new(vec![bytes]), STEPS);
    let sine = |bytes: Vec<u8>| (File::new(vec![bytes]), Duration::from_millis(250));
    // The first of AAC pays for the tables that its decoder then keeps.
    let tables = |samples, tables| (File::new(vec![m4a(12, samples, tables)]), STEPS * 12);
    let cases = [
        (
            "MP4, 25 min of tables",
            tables(64_600, Tables::Sizes),
            BOUND,
        ),
        (
            "MP4, 90 min of tables",
            tables(232_558, Tables::Sizes),
            LONG_BOUND,
        ),
        (
            "MP4, largest sizes",
            tables(523_000, Tables::Sizes),
            TABLES_BOUND,
        ),
        (
            "MP4, largest offsets",
            tables(261_000, Tables::Offsets),
            TABLES_BOUND,
        ),
        (
            "MP4, largest wide offsets",
            tables(174_000, Tables::WideOffsets),
            TABLES_BOUND,
        ),
        (
            "MP4, largest chunk runs",
            tables(104_000, Tables::Chunks),
            TABLES_BOUND,
        ),
        (
            "MP4, largest times",
            tables(174_000, Tables::Times),
            TABLES_BOUND,
        ),
        (
            "MP4, runs of no chunk",
            whole(m4a(1, SAMPLES, Tables::Runs)),
            RUNS_BOUND,
        ),
        ("FLAC picture", whole(flac_picture()), BOUND),
        ("MP3 picture", whole(id3_picture("steps.mp3")), BOUND),
        ("AAC picture", whole(id3_picture("steps.aac")), BOUND),
        ("HE-AAC v1, MP4", sine(fixture("sine-he.m4a")), BOUND),
        ("HE-AAC v2, MP4", sine(fixture("sine-he2.m4a")), BOUND),
        ("HE-AAC v2, ADTS", sine(fixture("sine-he2.aac")), BOUND),
        ("Vorbis", whole(fixture("steps.ogg")), BOUND + VORBIS_TABLES),
        (
            "Vorbis picture",
            whole(ogg_picture("steps.ogg")),
            BOUND + VORBIS_TABLES,
        ),
        #[cfg(feature = "opus")]
        ("Opus picture", whole(ogg_picture("steps.opus")), BOUND),
        ("MP4 picture", whole(m4a(1, SAMPLES, Tables::Sizes)), BOUND),
        ("FLAC 24/192", flac_192(50), BOUND),
        ("WAV 24/192 picture", wav_picture(), BOUND),
    ];
    let mut peaks = Vec::new();
    for (what, (file, duration), bound) in cases {
        let before = LIVE.load(Relaxed);
        PEAK.store(before, Relaxed);
        let levels = track_levels(file, duration);
        let peak = PEAK.load(Relaxed) - before;
        eprintln!("{what}: {} KiB", peak / 1024);
        assert!(levels.is_ok(), "{what}: {:?}", levels.err());
        peaks.push((what, peak, bound));
    }
    for (what, peak, bound) in peaks {
        assert!(peak <= bound, "{what}: {peak} bytes");
    }
}
