//! Firmware file: UF2 in, the bytes to have in the flash out.

use melosik_bridge_core::version::MARK;

pub const FLASH_BASE: u32 = 0x1000_0000;
pub const SECTOR: usize = 4096;
pub const PAGE: usize = 256;

/// The Pico of the bridge has 2 MB; a larger file is not for it.
const FLASH_MAX: usize = 2 * 1024 * 1024;

const BLOCK: usize = 512;
const PAYLOAD: usize = 256;
const MAGIC_START0: u32 = 0x0a32_4655;
const MAGIC_START1: u32 = 0x9e5d_5157;
const MAGIC_END: u32 = 0x0ab1_6f30;
const FLAG_NOT_MAIN_FLASH: u32 = 0x0000_0001;
const FLAG_FAMILY: u32 = 0x0000_2000;
const FAMILY_RP2040: u32 = 0xe48b_ff56;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Firmware {
    /// From `FLASH_BASE`, whole pages, gaps left erased.
    pub data: Vec<u8>,
    pub version: Option<String>,
}

fn word(block: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([block[at], block[at + 1], block[at + 2], block[at + 3]])
}

impl Firmware {
    pub fn parse(file: &[u8]) -> Result<Self, String> {
        if file.is_empty() || !file.len().is_multiple_of(BLOCK) {
            return Err("not a UF2 file: wrong size".into());
        }
        let count = file.len() / BLOCK;
        let mut data = Vec::new();
        for (i, block) in file.as_chunks::<BLOCK>().0.iter().enumerate() {
            if word(block, 0) != MAGIC_START0
                || word(block, 4) != MAGIC_START1
                || word(block, BLOCK - 4) != MAGIC_END
            {
                return Err(format!("not a UF2 file: block {i}"));
            }
            let flags = word(block, 8);
            if flags & FLAG_NOT_MAIN_FLASH != 0
                || flags & FLAG_FAMILY == 0
                || word(block, 28) != FAMILY_RP2040
            {
                return Err(format!("block {i} is not for an RP2040"));
            }
            if word(block, 20) as usize != i || word(block, 24) as usize != count {
                return Err(format!("block {i} is out of sequence: truncated file?"));
            }
            let addr = word(block, 12);
            let at = addr.checked_sub(FLASH_BASE).map(|at| at as usize);
            let at = match at {
                Some(at) if at % PAGE == 0 && at + PAYLOAD <= FLASH_MAX => at,
                _ => return Err(format!("block {i} is outside the flash: {addr:#010x}")),
            };
            if word(block, 16) as usize != PAYLOAD {
                return Err(format!("block {i} does not hold {PAYLOAD} bytes"));
            }
            if data.len() < at + PAYLOAD {
                data.resize(at + PAYLOAD, 0xff);
            }
            data[at..at + PAYLOAD].copy_from_slice(&block[32..32 + PAYLOAD]);
        }
        if !boots(&data) {
            return Err("the first page is not a valid RP2040 boot stage".into());
        }
        let version = version(&data);
        Ok(Self { data, version })
    }
}

/// The test the RP2040 makes on the first page: when it fails, the chip stays in its bootloader.
pub fn boots(flash: &[u8]) -> bool {
    let Some(stage) = flash.get(..PAGE) else {
        return false;
    };
    crc32(&stage[..PAGE - 4]) == word(stage, PAGE - 4)
}

/// CRC-32/MPEG-2, the one of the RP2040 boot ROM: most significant bit first, not inverted.
fn crc32(bytes: &[u8]) -> u32 {
    bytes.iter().fold(u32::MAX, |crc, byte| {
        (0..8).fold(crc ^ (u32::from(*byte) << 24), |crc, _| {
            (crc << 1) ^ (if crc >> 31 == 1 { 0x04c1_1db7 } else { 0 })
        })
    })
}

pub(crate) fn version(data: &[u8]) -> Option<String> {
    let mark = MARK.as_bytes();
    let at = data.windows(mark.len()).position(|w| w == mark)? + mark.len();
    let text = &data[at..];
    let end = text.iter().position(|b| *b == 0)?;
    let text = std::str::from_utf8(&text[..end]).ok()?;
    (!text.is_empty() && text.bytes().all(|b| b.is_ascii_graphic())).then(|| text.to_owned())
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// A firmware of `pages` pages that names its version, its content depending on `seed`.
    pub fn sample(version: Option<&str>, pages: usize, seed: u8) -> Vec<u8> {
        let mut data: Vec<u8> = (0..pages * PAGE)
            .map(|i| (i / 7) as u8 ^ (i / PAGE) as u8 ^ seed)
            .collect();
        if let Some(version) = version {
            let text = format!("{MARK}{version}\0");
            let at = data.len() - PAGE + 3;
            data[at..at + text.len()].copy_from_slice(text.as_bytes());
        }
        let crc = crc32(&data[..PAGE - 4]);
        data[PAGE - 4..PAGE].copy_from_slice(&crc.to_le_bytes());
        data
    }

    pub fn uf2(data: &[u8]) -> Vec<u8> {
        let pages = data.chunks(PAGE);
        let count = pages.len() as u32;
        let mut file = Vec::new();
        for (i, page) in pages.enumerate() {
            let mut block = vec![0u8; BLOCK];
            let words = [
                MAGIC_START0,
                MAGIC_START1,
                FLAG_FAMILY,
                FLASH_BASE + (i * PAGE) as u32,
                PAYLOAD as u32,
                i as u32,
                count,
                FAMILY_RP2040,
            ];
            for (n, value) in words.iter().enumerate() {
                block[n * 4..n * 4 + 4].copy_from_slice(&value.to_le_bytes());
            }
            block[32..32 + page.len()].copy_from_slice(page);
            block[508..].copy_from_slice(&MAGIC_END.to_le_bytes());
            file.extend(block);
        }
        file
    }

    fn set(file: &mut [u8], block: usize, at: usize, value: u32) {
        let at = block * BLOCK + at;
        file[at..at + 4].copy_from_slice(&value.to_le_bytes());
    }

    #[test]
    fn reads_the_bytes_and_the_version() {
        let data = sample(Some("0.1.0+abc.grb"), 20, 1);
        let fw = Firmware::parse(&uf2(&data)).unwrap();
        assert_eq!(fw.data, data);
        assert_eq!(fw.version.as_deref(), Some("0.1.0+abc.grb"));
        let old = Firmware::parse(&uf2(&sample(None, 20, 1))).unwrap();
        assert_eq!(old.version, None);
    }

    #[test]
    fn a_gap_is_left_erased() {
        let mut file = uf2(&sample(None, 3, 1));
        set(&mut file, 2, 12, FLASH_BASE + 5 * PAGE as u32);
        let fw = Firmware::parse(&file).unwrap();
        assert_eq!(fw.data.len(), 6 * PAGE);
        assert!(fw.data[2 * PAGE..5 * PAGE].iter().all(|b| *b == 0xff));
    }

    #[test]
    fn an_unusable_version_is_no_version() {
        for text in ["", "a b", "caf\u{e9}"] {
            assert_eq!(version(format!("{MARK}{text}\0").as_bytes()), None);
        }
        assert_eq!(version(format!("{MARK}1.0").as_bytes()), None);
    }

    #[test]
    fn refuses_what_is_not_a_whole_rp2040_firmware() {
        let good = uf2(&sample(None, 20, 1));
        let bad = |edit: &dyn Fn(&mut Vec<u8>)| {
            let mut file = good.clone();
            edit(&mut file);
            Firmware::parse(&file).unwrap_err()
        };
        assert!(Firmware::parse(&[]).is_err());
        assert!(bad(&|f| f.truncate(700)).contains("wrong size"));
        assert!(bad(&|f| f.truncate(5 * BLOCK)).contains("truncated"));
        assert!(bad(&|f| set(f, 1, 0, 0)).contains("not a UF2"));
        assert!(bad(&|f| set(f, 1, 4, 0)).contains("not a UF2"));
        assert!(bad(&|f| set(f, 1, 508, 0)).contains("not a UF2"));
        assert!(bad(&|f| set(f, 1, 8, 0)).contains("RP2040"));
        assert!(bad(&|f| set(f, 1, 8, FLAG_FAMILY | 1)).contains("RP2040"));
        assert!(bad(&|f| set(f, 1, 28, 0xe48b_ff57)).contains("RP2040"));
        assert!(bad(&|f| set(f, 1, 20, 7)).contains("sequence"));
        assert!(bad(&|f| set(f, 1, 16, 128)).contains("256 bytes"));
        for addr in [
            0x2000_0000,
            FLASH_BASE + 3,
            FLASH_BASE - 256,
            FLASH_BASE + FLASH_MAX as u32,
        ] {
            assert!(bad(&|f| set(f, 1, 12, addr)).contains("outside the flash"));
        }
        assert!(bad(&|f| f[40] ^= 1).contains("boot stage"));
    }

    #[test]
    fn crc_is_the_one_of_the_boot_rom() {
        assert_eq!(crc32(b"123456789"), 0x0376_e6e7);
    }

    #[test]
    fn an_erased_or_short_flash_does_not_boot() {
        assert!(!boots(&[0xff; 4096]));
        assert!(!boots(&[0; 100]));
    }
}
