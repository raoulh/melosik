//! Stream formats, sample unpacking and I2S clock arithmetic.

/// Sampling rates advertised to the host, lowest first.
pub const RATES: [u32; 2] = [44_100, 48_000];

/// Rate used before the host sets one.
pub const DEFAULT_RATE: u32 = 48_000;

/// I2S frame: two 32-bit slots, so BCLK is always 64 fs whatever the USB sample width.
pub const BCLK_PER_FRAME: u32 = 64;

/// The PIO program spends two instructions per BCLK period.
pub const PIO_CYCLES_PER_FRAME: u32 = 2 * BCLK_PER_FRAME;

/// One stereo frame as written to the PIO: left then right, MSB first, left-justified in 32 bits.
pub type Frame = [u32; 2];

/// USB sample format, one per streaming alternate setting.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SampleFormat {
    S16,
    S24,
}

impl SampleFormat {
    pub const ALL: [SampleFormat; 2] = [SampleFormat::S16, SampleFormat::S24];

    /// Streaming interface alternate setting that carries this format; 0 is the idle setting.
    pub const fn alt_setting(self) -> u8 {
        match self {
            SampleFormat::S16 => 1,
            SampleFormat::S24 => 2,
        }
    }

    pub const fn from_alt_setting(alt: u8) -> Option<SampleFormat> {
        match alt {
            1 => Some(SampleFormat::S16),
            2 => Some(SampleFormat::S24),
            _ => None,
        }
    }

    /// Bytes per sample on the bus (UAC bSubframeSize).
    pub const fn subslot_size(self) -> u8 {
        match self {
            SampleFormat::S16 => 2,
            SampleFormat::S24 => 3,
        }
    }

    pub const fn bit_resolution(self) -> u8 {
        match self {
            SampleFormat::S16 => 16,
            SampleFormat::S24 => 24,
        }
    }

    pub const fn frame_bytes(self) -> usize {
        2 * self.subslot_size() as usize
    }

    /// Largest isochronous packet: one frame more than the highest rate brings per
    /// millisecond, room the host needs when the feedback asks it to speed up.
    pub const fn max_packet_size(self) -> u16 {
        let max_rate = RATES[RATES.len() - 1];
        ((max_rate / 1000 + 1) as usize * self.frame_bytes()) as u16
    }

    /// Decodes one packet into frames; a trailing partial frame is dropped.
    /// Returns the number of frames produced.
    pub fn unpack(self, packet: &[u8], mut sink: impl FnMut(Frame)) -> usize {
        let fb = self.frame_bytes();
        let sub = self.subslot_size() as usize;
        let mut n = 0;
        for frame in packet.chunks_exact(fb) {
            let (l, r) = frame.split_at(sub);
            sink([self.left_justify(l), self.left_justify(r)]);
            n += 1;
        }
        n
    }

    fn left_justify(self, s: &[u8]) -> u32 {
        match self {
            SampleFormat::S16 => (u32::from(s[0]) << 16) | (u32::from(s[1]) << 24),
            SampleFormat::S24 => {
                (u32::from(s[0]) << 8) | (u32::from(s[1]) << 16) | (u32::from(s[2]) << 24)
            }
        }
    }
}

/// Max packet size of the data endpoint, which both alternate settings share: Linux puts
/// alternate settings in one PCM only when they use the same data endpoint.
pub const STREAM_PACKET_SIZE: u16 = {
    let mut max = 0;
    let mut i = 0;
    while i < SampleFormat::ALL.len() {
        let size = SampleFormat::ALL[i].max_packet_size();
        if size > max {
            max = size;
        }
        i += 1;
    }
    max
};

pub fn is_supported_rate(rate: u32) -> bool {
    RATES.contains(&rate)
}

/// UAC1 carries rates as 3 little-endian bytes.
pub const fn rate_to_bytes(rate: u32) -> [u8; 3] {
    [rate as u8, (rate >> 8) as u8, (rate >> 16) as u8]
}

pub fn rate_from_bytes(b: &[u8]) -> Option<u32> {
    match b {
        [a, b, c, ..] => Some(u32::from(*a) | (u32::from(*b) << 8) | (u32::from(*c) << 16)),
        _ => None,
    }
}

/// PIO clock divider in 16.8 fixed point for a sampling rate, rounded to nearest.
pub fn pio_divider_q8(sys_hz: u32, rate: u32) -> u32 {
    let num = u64::from(sys_hz) * 256;
    let den = u64::from(rate) * u64::from(PIO_CYCLES_PER_FRAME);
    ((num + den / 2) / den) as u32
}

/// Sampling rate the divider really produces, in millihertz: the fractional divider does
/// not hit 44.1 or 48 kHz exactly, and the feedback must report the real rate.
pub fn actual_rate_mhz(sys_hz: u32, divider_q8: u32) -> u64 {
    let num = u64::from(sys_hz) * 256 * 1000;
    let den = u64::from(divider_q8) * u64::from(PIO_CYCLES_PER_FRAME);
    (num + den / 2) / den
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alt_settings_round_trip() {
        // The firmware declares the alternate settings in the order of ALL.
        for (i, f) in SampleFormat::ALL.into_iter().enumerate() {
            assert_eq!(usize::from(f.alt_setting()), i + 1);
            assert_eq!(SampleFormat::from_alt_setting(f.alt_setting()), Some(f));
        }
        assert_eq!(SampleFormat::from_alt_setting(0), None);
        assert_eq!(SampleFormat::from_alt_setting(3), None);
    }

    #[test]
    fn packet_sizes() {
        assert_eq!(SampleFormat::S16.frame_bytes(), 4);
        assert_eq!(SampleFormat::S24.frame_bytes(), 6);
        assert_eq!(SampleFormat::S16.max_packet_size(), 196);
        assert_eq!(SampleFormat::S24.max_packet_size(), 294);
        assert_eq!(SampleFormat::S16.bit_resolution(), 16);
        assert_eq!(SampleFormat::S24.bit_resolution(), 24);
    }

    #[test]
    fn stream_packet_fits_every_format() {
        assert_eq!(STREAM_PACKET_SIZE, 294);
        for f in SampleFormat::ALL {
            assert!(f.max_packet_size() <= STREAM_PACKET_SIZE);
        }
    }

    #[test]
    fn unpack_16_bit_left_justifies() {
        let mut out = [[0u32; 2]; 2];
        let mut i = 0;
        let n = SampleFormat::S16.unpack(
            &[0x34, 0x12, 0xff, 0x80, 0x01, 0x00, 0xff, 0xff, 0x99],
            |f| {
                out[i] = f;
                i += 1;
            },
        );
        assert_eq!(n, 2);
        assert_eq!(out[0], [0x1234_0000, 0x80ff_0000]);
        assert_eq!(out[1], [0x0001_0000, 0xffff_0000]);
    }

    #[test]
    fn unpack_24_bit_left_justifies() {
        let mut out = [0u32; 2];
        let n = SampleFormat::S24.unpack(&[0x56, 0x34, 0x12, 0x01, 0x00, 0x80, 0xaa], |f| out = f);
        assert_eq!(n, 1);
        assert_eq!(out, [0x1234_5600, 0x8000_0100]);
    }

    #[test]
    fn unpack_empty_packet() {
        assert_eq!(
            SampleFormat::S24.unpack(&[1, 2, 3], |_| panic!("no frame")),
            0
        );
    }

    #[test]
    fn rates_bytes_round_trip() {
        for r in RATES {
            assert!(is_supported_rate(r));
            assert_eq!(rate_from_bytes(&rate_to_bytes(r)), Some(r));
        }
        assert_eq!(rate_to_bytes(44_100), [0x44, 0xac, 0x00]);
        assert_eq!(rate_from_bytes(&[1, 2]), None);
        assert!(!is_supported_rate(96_000));
        assert!(is_supported_rate(DEFAULT_RATE));
    }

    #[test]
    fn divider_and_actual_rate() {
        let sys = 125_000_000;
        let d48 = pio_divider_q8(sys, 48_000);
        assert_eq!(d48, 5208);
        let a48 = actual_rate_mhz(sys, d48);
        assert_eq!(a48, 48_003_072);
        let d44 = pio_divider_q8(sys, 44_100);
        let a44 = actual_rate_mhz(sys, d44);
        for (want, got) in [(48_000_000u64, a48), (44_100_000, a44)] {
            let ppm = (got.abs_diff(want)) * 1_000_000 / want;
            assert!(ppm < 100, "{got} mHz is {ppm} ppm off");
        }
    }
}
