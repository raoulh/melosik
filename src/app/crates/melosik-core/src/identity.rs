use std::fmt;
use std::str::FromStr;

/// Player MAC address, the identity LMS knows the player by.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Mac(pub [u8; 6]);

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("invalid MAC address, expected ab:cd:ef:12:34:56")]
pub struct MacParseError;

impl fmt::Display for Mac {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [a, b, c, d, e, g] = self.0;
        write!(f, "{a:02x}:{b:02x}:{c:02x}:{d:02x}:{e:02x}:{g:02x}")
    }
}

impl FromStr for Mac {
    type Err = MacParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let mut bytes = [0u8; 6];
        let mut parts = s.split(':');
        for byte in &mut bytes {
            let part = parts.next().ok_or(MacParseError)?;
            // from_str_radix alone would accept a sign and a single digit.
            if part.len() != 2 || !part.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err(MacParseError);
            }
            *byte = u8::from_str_radix(part, 16).map_err(|_| MacParseError)?;
        }
        if parts.next().is_some() {
            return Err(MacParseError);
        }
        Ok(Mac(bytes))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlayerIdentity {
    pub mac: Mac,
    pub name: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAC: Mac = Mac([0xab, 0xcd, 0xef, 0x12, 0x34, 0x56]);

    #[test]
    fn displays_lowercase_with_leading_zeros() {
        assert_eq!(MAC.to_string(), "ab:cd:ef:12:34:56");
        assert_eq!(Mac([0, 1, 2, 3, 4, 5]).to_string(), "00:01:02:03:04:05");
    }

    #[test]
    fn round_trips() {
        assert_eq!(MAC.to_string().parse::<Mac>(), Ok(MAC));
    }

    #[test]
    fn accepts_both_cases() {
        assert_eq!("AB:CD:EF:12:34:56".parse::<Mac>(), Ok(MAC));
        assert_eq!("aB:cD:Ef:12:34:56".parse::<Mac>(), Ok(MAC));
    }

    #[test]
    fn rejects_wrong_length() {
        for s in [
            "",
            "ab:cd:ef:12:34",
            "ab:cd:ef:12:34:56:78",
            "ab:cd:ef:12:34:5",
            "ab:cd:ef:12:34:567",
        ] {
            assert_eq!(s.parse::<Mac>(), Err(MacParseError), "{s}");
        }
    }

    #[test]
    fn rejects_wrong_separator() {
        for s in [
            "ab-cd-ef-12-34-56",
            "ab cd ef 12 34 56",
            "abcdef123456",
            "ab:cd:ef:12:34-56",
        ] {
            assert_eq!(s.parse::<Mac>(), Err(MacParseError), "{s}");
        }
    }

    #[test]
    fn rejects_non_hex_digit() {
        for s in [
            "ab:cd:ef:12:34:5g",
            "zz:cd:ef:12:34:56",
            "+b:cd:ef:12:34:56",
            "ab:cd:ef:12:34: 6",
        ] {
            assert_eq!(s.parse::<Mac>(), Err(MacParseError), "{s}");
        }
    }
}
