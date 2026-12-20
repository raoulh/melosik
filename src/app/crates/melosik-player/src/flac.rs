//! A FLAC stream that starts on a frame, as LMS sends it after a seek: no `fLaC` marker and no
//! STREAMINFO. The format is read off the first frame header, and a STREAMINFO made from it is
//! put in front for symphonia, which reads nothing else from it before the frames.

/// Bytes scanned for the first frame header before the stream is given up.
pub(crate) const SCAN: usize = 64 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Frame {
    pub block: u32,
    /// Variable block size: the header numbers samples, not frames.
    pub variable: bool,
    pub rate: u32,
    pub channels: u8,
    pub bits: u8,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Scan {
    /// The first valid frame header and its offset.
    At(usize, Frame),
    /// Nothing before this offset can start a frame; the rest needs more bytes.
    More(usize),
}

#[derive(Debug, PartialEq, Eq)]
enum Header {
    Invalid,
    Short,
    /// A valid header whose rate or sample size is left to the STREAMINFO.
    Unknown,
    Valid(Frame),
}

/// Finds the first frame header from `from` on. A false sync in the audio passes its CRC-8
/// once in 256, after the reserved bits and codes: rare enough for the first frame of a
/// stream, which LMS cuts on a header anyway.
pub(crate) fn find(buf: &[u8], from: usize) -> Result<Scan, &'static str> {
    for at in from..buf.len() {
        match header(&buf[at..]) {
            Header::Invalid => {}
            Header::Short => return Ok(Scan::More(at)),
            Header::Unknown => {
                return Err("FLAC frame takes its format from the STREAMINFO, not sent");
            }
            Header::Valid(f) => return Ok(Scan::At(at, f)),
        }
    }
    Ok(Scan::More(buf.len()))
}

// RFC 9639, section 9.1.
fn header(b: &[u8]) -> Header {
    let Some(&[sync, kind, sizes, layout]) = b.get(..4) else {
        return if b.first().is_none_or(|&s| s == 0xFF) && b.get(1).is_none_or(|&k| k & 0xFE == 0xF8)
        {
            Header::Short
        } else {
            Header::Invalid
        };
    };
    if sync != 0xFF || kind & 0xFE != 0xF8 {
        return Header::Invalid;
    }
    let (block_code, rate_code) = (sizes >> 4, sizes & 0x0F);
    let (channel_code, bits_code) = (layout >> 4, (layout >> 1) & 0x07);
    if block_code == 0 || rate_code == 15 || channel_code > 10 || bits_code == 3 || layout & 1 != 0
    {
        return Header::Invalid;
    }
    let variable = kind & 1 == 1;
    let Some(number) = coded_number(&b[4..], variable) else {
        return if b.len() < 4 + 7 {
            Header::Short
        } else {
            Header::Invalid
        };
    };
    let mut at = 4 + number;
    let mut field = |len: usize| -> Option<u32> {
        let bytes = b.get(at..at + len)?;
        at += len;
        Some(bytes.iter().fold(0, |v, &x| v << 8 | u32::from(x)))
    };
    let block = match block_code {
        1 => Some(192),
        2..=5 => Some(576 << (block_code - 2)),
        6 => field(1).map(|n| n + 1),
        7 => field(2).map(|n| n + 1),
        _ => Some(256 << (block_code - 8)),
    };
    let rate = match rate_code {
        0 => Some(0),
        1..=11 => Some(RATES[usize::from(rate_code) - 1]),
        12 => field(1).map(|k| k * 1000),
        13 => field(2),
        _ => field(2).map(|t| t * 10),
    };
    let (Some(block), Some(rate), Some(&crc)) = (block, rate, b.get(at)) else {
        return Header::Short;
    };
    if crc8(&b[..at]) != crc {
        return Header::Invalid;
    }
    let bits = [0, 8, 12, 0, 16, 20, 24, 32][usize::from(bits_code)];
    if rate_code == 0 || bits == 0 {
        return Header::Unknown;
    }
    if rate == 0 {
        return Header::Invalid;
    }
    Header::Valid(Frame {
        block,
        variable,
        rate,
        channels: if channel_code < 8 {
            channel_code + 1
        } else {
            2
        },
        bits,
    })
}

const RATES: [u32; 11] = [
    88_200, 176_400, 192_000, 8_000, 16_000, 22_050, 24_000, 32_000, 44_100, 48_000, 96_000,
];

/// Length of the UTF-8-like frame or sample number, `None` when malformed or cut.
fn coded_number(b: &[u8], variable: bool) -> Option<usize> {
    let first = *b.first()?;
    let len = match first.leading_ones() {
        0 => 1,
        1 | 8 => return None,
        n => usize::try_from(n).ok()?,
    };
    // A frame number fits 31 bits, 6 bytes; a sample number 36 bits, 7 bytes.
    if len > if variable { 7 } else { 6 } {
        return None;
    }
    b.get(1..len)?
        .iter()
        .all(|&c| c & 0xC0 == 0x80)
        .then_some(len)
}

fn crc8(data: &[u8]) -> u8 {
    data.iter().fold(0, |crc, &b| {
        (0..8).fold(
            crc ^ b,
            |c, _| {
                if c & 0x80 == 0 { c << 1 } else { c << 1 ^ 0x07 }
            },
        )
    })
}

/// `fLaC` and a last STREAMINFO block that the frames of `f` pass symphonia's checks against.
pub(crate) fn stream_info(f: &Frame) -> Vec<u8> {
    // symphonia takes a fixed block size from equal bounds, a variable one from different
    // bounds; a shorter last frame stays within them.
    let (min, max) = if f.variable {
        (16, u16::MAX)
    } else {
        let n = u16::try_from(f.block.max(16)).unwrap_or(u16::MAX);
        (n, n)
    };
    // Verbatim subframes, one more bit on a side channel: the bound of the packet the engine
    // waits for.
    let frame_max = u32::from(max) * u32::from(f.channels) * (u32::from(f.bits) + 1) / 8 + 64;
    let packed =
        u64::from(f.rate) << 44 | u64::from(f.channels - 1) << 41 | u64::from(f.bits - 1) << 36;
    let mut out = Vec::with_capacity(42);
    out.extend_from_slice(b"fLaC");
    out.extend_from_slice(&[0x80, 0, 0, 34]);
    out.extend_from_slice(&min.to_be_bytes());
    out.extend_from_slice(&max.to_be_bytes());
    out.extend_from_slice(&[0, 0, 0]);
    out.extend_from_slice(&frame_max.to_be_bytes()[1..]);
    out.extend_from_slice(&packed.to_be_bytes());
    out.extend_from_slice(&[0; 16]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    // Header bytes with their CRC appended.
    fn with_crc(mut h: Vec<u8>) -> Vec<u8> {
        h.push(crc8(&h));
        h
    }

    const CD: Frame = Frame {
        block: 4096,
        variable: false,
        rate: 44_100,
        channels: 2,
        bits: 16,
    };

    #[test]
    fn crc8_matches_the_check_value_of_the_flac_polynomial() {
        assert_eq!(crc8(b"123456789"), 0xF4);
    }

    #[test]
    fn a_cd_frame_header_reads_its_format() {
        // Block code 12 (4096), rate 9 (44.1 kHz), left/side (9), 16 bits (4), frame 5.
        let h = with_crc(vec![0xFF, 0xF8, 0xC9, 0x98, 0x05]);
        assert_eq!(find(&h, 0), Ok(Scan::At(0, CD)));
    }

    #[test]
    fn explicit_fields_follow_the_coded_number() {
        // 8-bit block - 1, 16-bit rate in tens of Hz, mono 24 bits, a two-byte sample number.
        let h = with_crc(vec![0xFF, 0xF9, 0x6E, 0x0C, 0xC2, 0x80, 0xFF, 0x12, 0xC0]);
        let f = Frame {
            block: 256,
            variable: true,
            rate: 48_000,
            channels: 1,
            bits: 24,
        };
        assert_eq!(find(&h, 0), Ok(Scan::At(0, f)));
        let h = with_crc(vec![0xFF, 0xF8, 0x7C, 0x7E, 0x00, 0x10, 0x00, 0x30]);
        let f = Frame {
            block: 4097,
            variable: false,
            rate: 48_000,
            channels: 8,
            bits: 32,
        };
        assert_eq!(find(&h, 0), Ok(Scan::At(0, f)));
        let h = with_crc(vec![0xFF, 0xF8, 0x1D, 0x02, 0x00, 0x56, 0x22]);
        assert_eq!(
            find(&h, 0),
            Ok(Scan::At(
                0,
                Frame {
                    block: 192,
                    rate: 22_050,
                    channels: 1,
                    bits: 8,
                    variable: false
                }
            ))
        );
    }

    #[test]
    fn every_table_entry_decodes() {
        for (code, block) in [(2, 576), (5, 4608), (8, 256), (15, 32_768)] {
            let h = with_crc(vec![0xFF, 0xF8, code << 4 | 9, 0x18, 0]);
            let Ok(Scan::At(0, f)) = find(&h, 0) else {
                panic!("block code {code}")
            };
            assert_eq!(f.block, block);
        }
        for (code, rate) in RATES.iter().enumerate() {
            let h = with_crc(vec![0xFF, 0xF8, 0xC0 | (code as u8 + 1), 0x18, 0]);
            let Ok(Scan::At(0, f)) = find(&h, 0) else {
                panic!("rate code {code}")
            };
            assert_eq!(f.rate, *rate);
        }
        for (code, bits) in [(1, 8), (2, 12), (4, 16), (5, 20), (6, 24), (7, 32)] {
            let h = with_crc(vec![0xFF, 0xF8, 0xC9, 0x10 | code << 1, 0]);
            let Ok(Scan::At(0, f)) = find(&h, 0) else {
                panic!("bits code {code}")
            };
            assert_eq!(f.bits, bits);
        }
        for (code, channels) in [(0, 1), (7, 8), (8, 2), (10, 2)] {
            let h = with_crc(vec![0xFF, 0xF8, 0xC9, code << 4 | 0x08, 0]);
            let Ok(Scan::At(0, f)) = find(&h, 0) else {
                panic!("channel code {code}")
            };
            assert_eq!(f.channels, channels);
        }
    }

    #[test]
    fn the_scan_skips_what_is_not_a_header() {
        let good = with_crc(vec![0xFF, 0xF8, 0xC9, 0x98, 0x05]);
        let mut bad_crc = good.clone();
        bad_crc[4] ^= 1;
        let mut buf = vec![0x12, 0xFF, 0x00, 0xFF];
        for reject in [
            vec![0xFF, 0xF8, 0x09, 0x98, 0x00],             // block code 0
            vec![0xFF, 0xF8, 0xCF, 0x98, 0x00],             // rate code 15
            vec![0xFF, 0xF8, 0xC9, 0xB8, 0x00],             // channel code 11
            vec![0xFF, 0xF8, 0xC9, 0x96, 0x00],             // sample size code 3
            vec![0xFF, 0xF8, 0xC9, 0x99, 0x00],             // reserved bit
            vec![0xFF, 0xFA, 0xC9, 0x98, 0x00],             // reserved sync bit
            vec![0xFF, 0xF8, 0xC9, 0x98, 0x80],             // lone continuation byte
            vec![0xFF, 0xF8, 0xC9, 0x98, 0xC2, 0x00],       // bad continuation
            vec![0xFF, 0xF8, 0xC9, 0x98, 0xFF, 0x80],       // eight leading ones
            vec![0xFF, 0xF8, 0xC9, 0x98, 0xFE, 0x80, 0x80], // 7 bytes, fixed blocking
            vec![0xFF, 0xF8, 0xCC, 0x98, 0x00, 0x00],       // rate of 0 kHz
        ] {
            buf.extend(with_crc(reject));
        }
        buf.extend(&bad_crc);
        buf.extend(&good);
        assert_eq!(find(&buf, 0), Ok(Scan::At(buf.len() - good.len(), CD)));
    }

    #[test]
    fn a_header_cut_by_the_buffer_asks_for_more() {
        let good = with_crc(vec![0xFF, 0xF8, 0xC9, 0x98, 0xC2, 0x80]);
        for cut in 1..good.len() {
            let mut buf = vec![0x00, 0x01];
            buf.extend(&good[..cut]);
            assert_eq!(find(&buf, 0), Ok(Scan::More(2)), "cut at {cut}");
        }
        let explicit = with_crc(vec![0xFF, 0xF8, 0x7D, 0x18, 0x00, 0x10, 0x00, 0xAC, 0x44]);
        for cut in 5..explicit.len() {
            assert_eq!(find(&explicit[..cut], 0), Ok(Scan::More(0)), "cut at {cut}");
        }
        assert_eq!(find(&[0x00, 0x01], 0), Ok(Scan::More(2)));
        assert_eq!(find(&[0xFF, 0x00], 0), Ok(Scan::More(2)));
        assert_eq!(find(&[0xFF, 0xF8, 0x00, 0x12], 1), Ok(Scan::More(4)));
    }

    #[test]
    fn a_format_left_to_the_streaminfo_cannot_be_played() {
        for h in [
            vec![0xFF, 0xF8, 0xC0, 0x98, 0x00],
            vec![0xFF, 0xF8, 0xC9, 0x90, 0x00],
        ] {
            assert!(find(&with_crc(h), 0).is_err());
        }
    }

    #[test]
    fn the_streaminfo_carries_the_frame_format() {
        let s = stream_info(&CD);
        assert_eq!(s.len(), 42);
        assert_eq!(&s[..8], b"fLaC\x80\x00\x00\x22");
        assert_eq!(&s[8..12], &[0x10, 0x00, 0x10, 0x00]);
        assert_eq!(&s[12..15], &[0, 0, 0]);
        // 4096 * 2 * 17 / 8 + 64 = 17472.
        assert_eq!(&s[15..18], &[0x00, 0x44, 0x40]);
        // 44100 Hz in 20 bits, 1 (stereo) in 3, 15 (16 bits) in 5, 36 bits of zero.
        assert_eq!(&s[18..26], &[0x0A, 0xC4, 0x42, 0xF0, 0, 0, 0, 0]);
        assert_eq!(&s[26..], &[0; 16]);
        let v = stream_info(&Frame {
            variable: true,
            block: 8,
            ..CD
        });
        assert_eq!(&v[8..12], &[0x00, 0x10, 0xFF, 0xFF]);
        let short = stream_info(&Frame { block: 8, ..CD });
        assert_eq!(&short[8..12], &[0x00, 0x10, 0x00, 0x10]);
    }
}
