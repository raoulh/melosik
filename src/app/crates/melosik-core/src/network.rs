//! The network as the screens see it, and what they may ask of it.

use std::fmt;
use std::net::IpAddr;
use std::sync::Arc;
use std::sync::atomic::{Ordering, compiler_fence};

use crate::Mac;

/// A Wi-Fi network name: 1 to 32 bytes chosen by whoever set up the access point, in no known
/// encoding. `Display` is for people; only the bytes identify the network.
#[derive(Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Ssid(Vec<u8>);

impl Ssid {
    pub const MAX_BYTES: usize = 32;

    /// `None` for an empty name (a hidden network) or one longer than the standard allows.
    pub fn new(bytes: impl Into<Vec<u8>>) -> Option<Self> {
        let bytes = bytes.into();
        (1..=Self::MAX_BYTES)
            .contains(&bytes.len())
            .then_some(Self(bytes))
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }
}

impl fmt::Display for Ssid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for c in String::from_utf8_lossy(&self.0).chars() {
            let shown = if unseen(c) {
                char::REPLACEMENT_CHARACTER
            } else {
                c
            };
            write!(f, "{shown}")?;
        }
        Ok(())
    }
}

/// Drawn as nothing, or changing the order of what is around: two names a reader cannot tell
/// apart, or a sentence that says something else.
fn unseen(c: char) -> bool {
    c.is_control()
        || matches!(c,
            // Direction marks, embeddings, overrides and isolates.
            '\u{61c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'
            // Of no width.
            | '\u{200b}'..='\u{200d}' | '\u{2060}' | '\u{feff}'
            // Line and paragraph separators.
            | '\u{2028}' | '\u{2029}')
}

/// Escaped, so that a name cannot forge a log line.
impl fmt::Debug for Ssid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Ssid(\"{}\")", self.0.escape_ascii())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PasswordError {
    TooShort,
    TooLong,
    /// A line break or another control character: no access point accepts one.
    ControlCharacter,
}

/// A Wi-Fi password. `Debug` shows nothing of it, clones share one copy, and the last one to go
/// overwrites the bytes.
#[derive(Clone, PartialEq, Eq)]
pub struct Password(Arc<Secret>);

impl Password {
    /// In bytes, as the access point counts them: an accent takes two.
    pub const MIN_BYTES: usize = 8;
    pub const MAX_BYTES: usize = 63;

    /// Takes the text over: a refused one is overwritten too.
    pub fn new(text: String) -> Result<Self, PasswordError> {
        let secret = Secret::new(text.into_bytes());
        let bytes = secret.as_bytes();
        if bytes.len() < Self::MIN_BYTES {
            Err(PasswordError::TooShort)
        } else if bytes.len() > Self::MAX_BYTES {
            Err(PasswordError::TooLong)
        } else if bytes.iter().any(u8::is_ascii_control) {
            Err(PasswordError::ControlCharacter)
        } else {
            Ok(Self(Arc::new(secret)))
        }
    }

    pub fn as_bytes(&self) -> &[u8] {
        self.0.as_bytes()
    }
}

impl fmt::Debug for Password {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Password(..)")
    }
}

/// Bytes overwritten when dropped, and that `Debug` does not show.
#[derive(PartialEq, Eq)]
pub struct Secret(Vec<u8>);

impl Secret {
    /// `bytes` must not have been reallocated while it was filled: the copies left behind are
    /// out of reach.
    pub fn new(bytes: Vec<u8>) -> Self {
        Self(bytes)
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(..)")
    }
}

impl Drop for Secret {
    fn drop(&mut self) {
        wipe(&mut self.0);
    }
}

/// Clears what held a password, before its memory is freed.
pub fn wipe(bytes: &mut [u8]) {
    bytes.fill(0);
    // Without them the compiler may drop writes that nothing reads before the memory is freed.
    std::hint::black_box(&mut *bytes);
    compiler_fence(Ordering::SeqCst);
}

/// What the screens show. A part the config does not name is `None`; `wired` and `wifi` both
/// `None`: the device has no network of its own to set up.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NetworkView {
    pub wired: Option<Wired>,
    pub wifi: Option<Wifi>,
    /// Read only on a device whose config names neither of the two.
    pub host: Option<Host>,
}

/// The interface a computer that manages its network by itself reaches the others through.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Host {
    pub address: IpAddr,
    pub mac: Option<Mac>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Wired {
    /// The interface is not there.
    #[default]
    Absent,
    NoCable,
    /// `address` is `None` until the network gives one.
    Connected {
        address: Option<IpAddr>,
        /// The one of the interface.
        mac: Option<Mac>,
    },
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Wifi {
    /// The Wi-Fi service answers. It starts after the app, and may restart.
    pub ready: bool,
    pub current: Option<CurrentWifi>,
    /// One row per name, best level first. `None` until a first search has ended.
    pub networks: Option<Vec<WifiNetwork>>,
    pub searching: bool,
    /// The last join asked, kept once it has ended until `Cancel`, another join, or no screen
    /// watches anymore.
    pub join: Option<Join>,
    /// The last `Forget`, only when it did not go through. Kept like `join`.
    pub forget_failed: Option<ForgetFailed>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CurrentWifi {
    pub ssid: Ssid,
    /// `None` until a search has found it.
    pub level: Option<Level>,
    pub address: Option<IpAddr>,
    /// The one this device joined with, which is not always the one of the hardware.
    pub mac: Option<Mac>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct WifiNetwork {
    pub ssid: Ssid,
    pub level: Level,
    pub security: Security,
    /// Access points of this name do not all have the same protection. `security` is then the
    /// highest one this device can join, so an `Open` row may be the twin of a network it
    /// cannot join.
    pub mixed: bool,
    /// Joined before: no password to ask.
    pub known: bool,
}

/// The three steps of the level icon.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Weak,
    Fair,
    Good,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Security {
    /// A kind of protection this device cannot join with a password.
    Unsupported,
    Open,
    Password,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Join {
    pub ssid: Ssid,
    pub state: JoinState,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JoinState {
    Connecting,
    /// Not `saved`: the network works now, but it is lost at the next start of the device.
    /// Joining it again tries to save it again.
    Joined {
        saved: bool,
    },
    Failed(JoinError),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JoinError {
    WrongPassword,
    /// The network is not in range, or neither known nor in the list.
    NotFound,
    /// The network is there but the connection did not complete in time.
    NoAnswer,
    /// The Wi-Fi service is not there.
    Unavailable,
    /// The Wi-Fi service refuses the network, or could not read its name or password back
    /// after a restart.
    Refused,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ForgetFailed {
    pub ssid: Ssid,
    pub error: ForgetError,
}

/// Asking to forget the same network again tries again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ForgetError {
    /// The network is gone, but comes back at the next start of the device.
    NotSaved,
    /// The Wi-Fi service is not there or refuses: the network may still be known.
    Unavailable,
}

#[derive(Clone, Debug, PartialEq)]
pub enum NetworkCommand {
    /// What the screen on display needs. Nothing is read, and no search runs, without one.
    Watch(Watch),
    /// Search now rather than at the next round.
    Search,
    /// `password` is `None` for an open network or a known one. Ignored while a join runs. A
    /// network that is not known is looked for in the list: `Watch::Networks` must last until
    /// the join is asked, while a password is typed too.
    Join {
        ssid: Ssid,
        password: Option<Password>,
    },
    /// End the join that runs and go back to the network of before, or dismiss how the last
    /// join or forget ended.
    Cancel,
    Forget(Ssid),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Watch {
    #[default]
    Nothing,
    /// The state and the address of each network.
    State,
    /// The state and the networks in range.
    Networks,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_has_1_to_32_bytes_of_any_value() {
        assert_eq!(Ssid::new(""), None);
        assert_eq!(Ssid::new([b'a'; 33]), None);
        assert_eq!(Ssid::new([0xff; 32]).unwrap().as_bytes(), [0xff; 32]);
        assert_eq!(Ssid::new("a").unwrap().as_bytes(), b"a");
    }

    #[test]
    fn a_name_is_shown_without_its_control_characters() {
        let shown = |bytes: &[u8]| Ssid::new(bytes).unwrap().to_string();
        assert_eq!(
            shown("Café \"d'en\" face\\".as_bytes()),
            "Café \"d'en\" face\\"
        );
        assert_eq!(shown(b"a\nb\x1b[2J"), "a\u{fffd}b\u{fffd}[2J");
        assert_eq!(shown(b"\xffhome"), "\u{fffd}home");
    }

    #[test]
    fn a_name_is_shown_without_what_cannot_be_seen() {
        #[rustfmt::skip]
        let unseen = [
            // Direction.
            '\u{61c}', '\u{200e}', '\u{200f}', '\u{202a}', '\u{202c}', '\u{202e}', '\u{2066}', '\u{2069}',
            // No width.
            '\u{200b}', '\u{200d}', '\u{2060}', '\u{feff}',
            // Separators.
            '\u{2028}', '\u{2029}',
        ];
        for c in unseen {
            let name = Ssid::new(format!("ho{c}me")).unwrap();
            assert_eq!(name.to_string(), "ho\u{fffd}me", "{c:?}");
            assert_eq!(name.as_bytes(), format!("ho{c}me").as_bytes(), "{c:?}");
        }
        for seen in ['\u{200a}', '\u{2010}', '\u{202f}', '\u{2065}', '\u{2070}'] {
            let name = Ssid::new(format!("ho{seen}me")).unwrap();
            assert_eq!(name.to_string(), format!("ho{seen}me"));
        }
    }

    #[test]
    fn a_name_cannot_break_a_log_line() {
        let ssid = Ssid::new(b"a\n\"b\xe9".as_slice()).unwrap();
        assert_eq!(format!("{ssid:?}"), r#"Ssid("a\n\"b\xe9")"#);
    }

    #[test]
    fn a_password_is_8_to_63_bytes_without_control_characters() {
        let check = |text: &str| Password::new(text.to_string()).map(|p| p.as_bytes().to_vec());
        assert_eq!(check("1234567"), Err(PasswordError::TooShort));
        assert_eq!(check(&"é".repeat(32)), Err(PasswordError::TooLong));
        for bad in ["pass\nword", "password\0", "password\x7f", "\tpassword"] {
            assert_eq!(check(bad), Err(PasswordError::ControlCharacter), "{bad:?}");
        }
        for good in ["12345678", " \"a\\ é b\" ", &"x".repeat(63)] {
            assert_eq!(check(good), Ok(good.as_bytes().to_vec()));
        }
    }

    #[test]
    fn a_password_shows_nowhere_in_a_debug_print() {
        let command = NetworkCommand::Join {
            ssid: Ssid::new("home").unwrap(),
            password: Some(Password::new("correct horse".to_string()).unwrap()),
        };
        assert_eq!(
            format!("{command:?}"),
            r#"Join { ssid: Ssid("home"), password: Some(Password(..)) }"#
        );
        assert_eq!(
            format!("{:?}", Secret::new(b"horse".to_vec())),
            "Secret(..)"
        );
    }

    #[test]
    fn clones_of_a_password_share_one_copy() {
        let password = Password::new("correct horse".to_string()).unwrap();
        let clone = password.clone();
        assert_eq!(password.as_bytes().as_ptr(), clone.as_bytes().as_ptr());
        assert_eq!(password, clone);
    }

    #[test]
    fn wiping_leaves_nothing() {
        let mut bytes = b"correct horse".to_vec();
        wipe(&mut bytes);
        assert_eq!(bytes, vec![0; 13]);
    }
}
