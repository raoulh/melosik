//! The text protocol of the `wpa_supplicant` control socket: what is sent, and how replies and
//! events are read. Reference: <https://w1.fi/wpa_supplicant/devel/ctrl_iface_page.html>.
//!
//! A network name comes from whoever is in radio range: it leaves here only as hexadecimal, and
//! what the service prints of it is never searched for a keyword.

use std::fmt::Write;
use std::net::IpAddr;

use melosik_core::{Level, Mac, Password, Secret, Security, Ssid, WifiNetwork};

/// Longest reply of the service: a longer list comes in several.
pub const MAX_REPLY: usize = 8192;

/// Access points kept of one search, and rows shown. Far above what a home sees; a crowd of
/// made-up names must not fill the memory.
pub const MAX_ACCESS_POINTS: usize = 256;
pub const MAX_ROWS: usize = 64;

/// A reply of the list of networks shorter than this holds all of it.
const PAGED: usize = MAX_REPLY / 2;

/// The fields of a scan result to print: id, level, flags, name and the delimiter.
const SCAN_FIELDS: &str = "0x21881";

/// From these levels up the icon shows three, then two steps.
const GOOD_DBM: i32 = -60;
const FAIR_DBM: i32 = -70;

pub fn set_ssid(id: u32, ssid: &Ssid) -> String {
    let mut command = format!("SET_NETWORK {id} ssid ");
    for byte in ssid.as_bytes() {
        let _ = write!(command, "{byte:02x}");
    }
    command
}

/// The value runs from the first quote to the last one, so what is between needs no escape, and
/// `Password` has no control character. Filled at its exact size: growing would leave copies.
pub fn set_password(id: u32, password: &Password) -> Secret {
    let start = format!("SET_NETWORK {id} psk \"");
    let secret = password.as_bytes();
    let mut command = Vec::with_capacity(start.len() + secret.len() + 1);
    command.extend_from_slice(start.as_bytes());
    command.extend_from_slice(secret);
    command.push(b'"');
    Secret::new(command)
}

pub fn scan_results(from: u32) -> String {
    format!("BSS RANGE={from}- MASK={SCAN_FIELDS}")
}

/// Whether the service reads this name and this password back from its config file at the next
/// start. It writes them between quotes without an escape, and looks for a comment as follows:
/// a `#` after the closing quote it finds cuts the line, and the file is then refused whole.
pub fn storable(ssid: &Ssid, password: Option<&Password>) -> bool {
    // Any other name is written in hexadecimal.
    let quoted = ssid.as_bytes().iter().all(|b| (32..127).contains(b));
    (!quoted || survives(ssid.as_bytes())) && password.is_none_or(|p| survives(p.as_bytes()))
}

/// Follows `wpa_config_get_line` of `wpa_supplicant` 2.12 on `"value"`.
fn survives(value: &[u8]) -> bool {
    let quote = b'"';
    // Position 0 is the opening quote, `len + 1` the closing one.
    let at = |i: usize| {
        if i == 0 || i == value.len() + 1 {
            Some(quote)
        } else {
            value.get(i - 1).copied()
        }
    };
    let find = |wanted: u8, from: usize| (from..value.len() + 2).find(|i| at(*i) == Some(wanted));
    let mut start = 0;
    let mut comment = find(b'#', 0);
    while let Some(hash) = comment {
        let Some(open) = find(quote, start).filter(|open| *open <= hash) else {
            return false;
        };
        let Some(close) = find(quote, open + 1) else {
            return false;
        };
        start = close + 1;
        if start > hash {
            comment = find(b'#', start);
        }
    }
    true
}

/// Undoes the escapes the service prints a name with; `None` if they are not its own.
pub fn unescape(text: &[u8]) -> Option<Vec<u8>> {
    let mut bytes = Vec::with_capacity(text.len());
    let mut rest = text.iter().copied();
    while let Some(byte) = rest.next() {
        if byte != b'\\' {
            bytes.push(byte);
            continue;
        }
        bytes.push(match rest.next()? {
            b'n' => b'\n',
            b'r' => b'\r',
            b't' => b'\t',
            b'e' => 0x1b,
            b'x' => hex(rest.next()?)? << 4 | hex(rest.next()?)?,
            c @ (b'\\' | b'"') => c,
            _ => return None,
        });
    }
    Some(bytes)
}

fn hex(digit: u8) -> Option<u8> {
    char::from(digit)
        .to_digit(16)
        .and_then(|d| u8::try_from(d).ok())
}

/// `None` for a hidden name: empty, or as many zeros as it has bytes.
fn name(escaped: &[u8]) -> Option<Ssid> {
    let bytes = unescape(escaped)?;
    if bytes.iter().all(|b| *b == 0) {
        return None;
    }
    Ssid::new(bytes)
}

fn number<T: std::str::FromStr>(text: &[u8]) -> Option<T> {
    std::str::from_utf8(text).ok()?.trim().parse().ok()
}

fn lines(reply: &[u8]) -> impl Iterator<Item = &[u8]> {
    reply.split(|b| *b == b'\n').filter(|line| !line.is_empty())
}

pub fn is_ok(reply: &[u8]) -> bool {
    reply.trim_ascii() == b"OK"
}

/// The number of the network `ADD_NETWORK` has made.
pub fn added(reply: &[u8]) -> Option<u32> {
    number(reply)
}

#[derive(Debug, Clone, PartialEq)]
pub struct AccessPoint {
    pub ssid: Ssid,
    pub dbm: i32,
    pub security: Security,
}

#[derive(Debug, Default, PartialEq)]
pub struct ScanPage {
    pub found: Vec<AccessPoint>,
    /// Where the next page starts, `None` after the last one.
    pub next: Option<u32>,
}

pub fn parse_scan(reply: &[u8]) -> ScanPage {
    let mut page = ScanPage::default();
    let mut last = None;
    let mut end = false;
    let (mut ssid, mut dbm, mut security) = (None, None, None);
    for line in lines(reply) {
        if line.starts_with(b"====") || line.starts_with(b"####") {
            end = line.starts_with(b"####");
            if let (Some(ssid), Some(dbm), Some(security)) =
                (ssid.take(), dbm.take(), security.take())
            {
                page.found.push(AccessPoint {
                    ssid,
                    dbm,
                    security,
                });
            }
        } else if let Some(v) = line.strip_prefix(b"id=") {
            last = number::<u32>(v).or(last);
            (ssid, dbm, security) = (None, None, None);
        } else if let Some(v) = line.strip_prefix(b"level=") {
            dbm = number(v);
        } else if let Some(v) = line.strip_prefix(b"flags=") {
            security = parse_flags(v);
        } else if let Some(v) = line.strip_prefix(b"ssid=") {
            ssid = name(v);
        }
    }
    page.next = last.filter(|_| !end).and_then(|id| id.checked_add(1));
    page
}

/// `None` for what is not an access point.
fn parse_flags(flags: &[u8]) -> Option<Security> {
    let flags = std::str::from_utf8(flags).ok()?;
    let flags = || flags.split(['[', ']']).filter(|f| !f.is_empty());
    if !flags().any(|f| f == "ESS") {
        return None;
    }
    let mut security = Security::Open;
    for flag in flags() {
        let keys = flag
            .strip_prefix("WPA2-")
            .or_else(|| flag.strip_prefix("WPA-"));
        if let Some(keys) = keys {
            // The cipher follows the last kind of key: "PSK+SAE-CCMP". PSK-SHA256 is another
            // kind, which the service is not asked for.
            let by_password = |key: &str| {
                key == "PSK" || (key.starts_with("PSK-") && !key.starts_with("PSK-SHA256"))
            };
            if keys.split('+').any(by_password) {
                return Some(Security::Password);
            }
            security = Security::Unsupported;
        } else if ["WPA", "WEP", "RSN", "OSEN", "DPP"]
            .iter()
            .any(|p| flag.starts_with(p))
            || (flag.starts_with("OWE") && flag != "OWE-TRANS-OPEN")
        {
            security = Security::Unsupported;
        }
    }
    Some(security)
}

pub fn level(dbm: i32) -> Level {
    match dbm {
        GOOD_DBM.. => Level::Good,
        FAIR_DBM.. => Level::Fair,
        _ => Level::Weak,
    }
}

/// One row per name, best level first. The most protected kind this device can join is kept, so
/// that an open access point does not hide a password. It does hide a kind this device cannot
/// join: only `mixed` tells.
pub fn rows(found: Vec<AccessPoint>) -> Vec<WifiNetwork> {
    let mut best: Vec<(AccessPoint, bool)> = Vec::new();
    for ap in found {
        match best.iter_mut().find(|(b, _)| b.ssid == ap.ssid) {
            Some((row, mixed)) => {
                row.dbm = row.dbm.max(ap.dbm);
                *mixed |= row.security != ap.security;
                row.security = row.security.max(ap.security);
            }
            None => best.push((ap, false)),
        }
    }
    best.sort_by(|(a, _), (b, _)| b.dbm.cmp(&a.dbm).then_with(|| a.ssid.cmp(&b.ssid)));
    best.truncate(MAX_ROWS);
    best.into_iter()
        .map(|(ap, mixed)| WifiNetwork {
            ssid: ap.ssid,
            level: level(ap.dbm),
            security: ap.security,
            mixed,
            known: false,
        })
        .collect()
}

/// A network of the service's config, saved or being tried.
#[derive(Debug, Clone, PartialEq)]
pub struct Known {
    pub id: u32,
    /// `None` when it was added and never given a name.
    pub ssid: Option<Ssid>,
    pub current: bool,
    pub enabled: bool,
    /// Put aside for a while after failures: it is not looked for, even in range.
    pub held: bool,
}

#[derive(Debug, Default, PartialEq)]
pub struct KnownPage {
    pub networks: Vec<Known>,
    /// The number to ask the rest from, `None` when there is none.
    pub after: Option<u32>,
}

pub fn parse_known(reply: &[u8]) -> KnownPage {
    let mut page = KnownPage::default();
    let mut last = None;
    for line in lines(reply) {
        let mut fields = line.split(|b| *b == b'\t');
        // The header has no number.
        let Some(id) = fields.next().and_then(number) else {
            continue;
        };
        last = Some(id);
        let ssid = fields.next().and_then(name);
        let flags = fields.nth(1).unwrap_or_default();
        let has = |flag: &[u8]| flags.windows(flag.len()).any(|w| w == flag);
        page.networks.push(Known {
            id,
            ssid,
            current: has(b"[CURRENT]"),
            enabled: !has(b"[DISABLED]"),
            held: has(b"[TEMP-DISABLED]"),
        });
    }
    page.after = last.filter(|_| reply.len() > PAGED);
    page
}

#[derive(Debug, Default, PartialEq)]
pub struct Status {
    /// The network in use, once the access point has let this device in.
    pub connected: Option<(u32, Ssid)>,
    pub address: Option<IpAddr>,
    pub mac: Option<Mac>,
}

impl Status {
    pub fn is_on(&self, (id, ssid): &(u32, Option<Ssid>)) -> bool {
        let connected = self.connected.as_ref();
        connected.is_some_and(|(i, s)| i == id && Some(s) == ssid.as_ref())
    }
}

pub fn parse_status(reply: &[u8]) -> Status {
    let field = |key: &[u8]| {
        lines(reply).find_map(|line| line.strip_prefix(key).and_then(|v| v.strip_prefix(b"=")))
    };
    let completed = field(b"wpa_state") == Some(b"COMPLETED");
    Status {
        connected: field(b"id")
            .and_then(number)
            .zip(field(b"ssid").and_then(name))
            .filter(|_| completed),
        address: field(b"ip_address").and_then(number),
        mac: field(b"address").and_then(number),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    Connected {
        id: u32,
    },
    Disconnected,
    WrongPassword {
        id: u32,
    },
    /// Put aside for a while after failures of another kind.
    Held {
        id: u32,
    },
    NetworkNotFound,
    ScanDone,
    ScanFailed,
    Terminating,
}

/// The service sends events on the socket of the replies.
pub fn is_event(datagram: &[u8]) -> bool {
    datagram.starts_with(b"<") || datagram.starts_with(b"IFNAME=")
}

/// `None` for the many events nothing here depends on.
pub fn parse_event(datagram: &[u8]) -> Option<Event> {
    let after_priority = datagram.iter().position(|b| *b == b'>')? + 1;
    let text = datagram.get(after_priority..)?;
    let (kind, rest) = match text.iter().position(|b| *b == b' ') {
        Some(space) => text.split_at(space),
        None => (text, &[][..]),
    };
    let rest = rest.trim_ascii();
    match kind {
        b"CTRL-EVENT-CONNECTED" => {
            let start = rest.windows(4).position(|w| w == b"[id=")? + 4;
            let id = rest.get(start..)?.split(|b| *b == b' ' || *b == b']');
            Some(Event::Connected {
                id: id.into_iter().next().and_then(number)?,
            })
        }
        b"CTRL-EVENT-DISCONNECTED" => Some(Event::Disconnected),
        b"CTRL-EVENT-SSID-TEMP-DISABLED" => {
            // The name is printed between the two fields, not escaped: only the ends are safe.
            let mut words = rest.split(|b| *b == b' ');
            let id = words.next()?.strip_prefix(b"id=").and_then(number)?;
            Some(match words.next_back()? {
                b"reason=WRONG_KEY" => Event::WrongPassword { id },
                _ => Event::Held { id },
            })
        }
        b"CTRL-EVENT-NETWORK-NOT-FOUND" => Some(Event::NetworkNotFound),
        b"CTRL-EVENT-SCAN-RESULTS" => Some(Event::ScanDone),
        b"CTRL-EVENT-SCAN-FAILED" => Some(Event::ScanFailed),
        b"CTRL-EVENT-TERMINATING" => Some(Event::Terminating),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ssid(bytes: impl Into<Vec<u8>>) -> Ssid {
        Ssid::new(bytes).unwrap()
    }

    fn password(text: &str) -> Password {
        Password::new(text.to_owned()).unwrap()
    }

    /// Every byte a name may hold, by chunks of 32.
    fn hostile_names() -> Vec<Ssid> {
        let all: Vec<u8> = (0..=255).collect();
        let mut names: Vec<Ssid> = all.chunks(32).map(|c| ssid(c.to_vec())).collect();
        names.extend(
            [
                "a\" psk \"b",
                "x\nREMOVE_NETWORK all",
                "back\\slash \\x41 \\",
                "Café de l'été",
                " spaces ",
                "$(reboot)`reboot`",
                "\"",
            ]
            .map(ssid),
        );
        names.push(ssid([0xff; 32]));
        names
    }

    #[test]
    fn a_name_is_sent_as_hexadecimal_only() {
        assert_eq!(
            set_ssid(3, &ssid("a\" \n\u{e9}")),
            "SET_NETWORK 3 ssid 6122200ac3a9"
        );
        for name in hostile_names() {
            let command = set_ssid(0, &name);
            let value = command.strip_prefix("SET_NETWORK 0 ssid ").unwrap();
            assert_eq!(value.len(), 2 * name.as_bytes().len());
            assert!(value.bytes().all(|b| b.is_ascii_hexdigit()), "{command}");
        }
    }

    /// What `wpa_config_parse_string` keeps of a quoted value.
    fn as_the_service_reads(command: &[u8]) -> &[u8] {
        let mut fields = command.splitn(4, |b| *b == b' ');
        assert_eq!(fields.next(), Some(&b"SET_NETWORK"[..]));
        assert_eq!(fields.next(), Some(&b"7"[..]));
        assert_eq!(fields.next(), Some(&b"psk"[..]));
        let value = fields.next().unwrap().strip_prefix(b"\"").unwrap();
        let last = value.iter().rposition(|b| *b == b'"').unwrap();
        assert_eq!(last, value.len() - 1, "nothing after the last quote");
        &value[..last]
    }

    #[test]
    fn a_password_goes_through_whole_and_stays_out_of_debug() {
        for text in [
            "simple password",
            "\"quotes\" \" inside\"",
            "\\ back \\\" slash \\",
            "  leading and trailing  ",
            "été à Noël # 42",
            "a\" key_mgmt NONE \"",
        ] {
            let command = set_password(7, &password(text));
            assert_eq!(as_the_service_reads(command.as_bytes()), text.as_bytes());
            assert_eq!(format!("{command:?}"), "Secret(..)");
        }
    }

    #[test]
    fn what_the_config_file_cannot_hold_is_told() {
        let plain = ssid("home");
        for (text, expected) in [
            ("no special", true),
            ("hash # alone", true),
            ("##########", true),
            ("quote \" alone", true),
            ("hash # then \" quote", true),
            ("two \"\" quotes # hash", true),
            ("\"in quotes\"#hash", true),
            ("ab\"c#defg", false),
            ("quote \" then # hash", false),
            ("a\"b\"c\"d#efgh", false),
        ] {
            let password = password(text);
            assert_eq!(storable(&plain, Some(&password)), expected, "{text}");
            assert_eq!(storable(&ssid(text), None), expected, "{text}");
        }
        // Not printable: the file holds the hexadecimal form.
        assert!(storable(&ssid("caf\u{e9} \" # x"), None));
    }

    #[test]
    fn printed_names_are_read_back() {
        for name in hostile_names() {
            // The rules of printf_encode, in the service.
            let printed: Vec<u8> = name
                .as_bytes()
                .iter()
                .flat_map(|b| match *b {
                    b'"' => b"\\\"".to_vec(),
                    b'\\' => b"\\\\".to_vec(),
                    0x1b => b"\\e".to_vec(),
                    b'\n' => b"\\n".to_vec(),
                    b'\r' => b"\\r".to_vec(),
                    b'\t' => b"\\t".to_vec(),
                    b @ 32..=126 => vec![b],
                    b => format!("\\x{b:02x}").into_bytes(),
                })
                .collect();
            assert_eq!(unescape(&printed).as_deref(), Some(name.as_bytes()));
        }
        for bad in ["\\", "\\x", "\\x4", "\\xg0", "\\x0g", "\\q"] {
            assert_eq!(unescape(bad.as_bytes()), None, "{bad}");
        }
    }

    #[test]
    fn scan_results_are_read_by_page() {
        let page = parse_scan(
            b"id=4\nlevel=-48\nflags=[WPA2-PSK-CCMP][ESS]\nssid=a\\nflags=[ESS]\n====\n\
              id=5\nlevel=-80\nflags=[ESS]\nssid=\n====\n\
              id=6\nlevel=-61\nflags=[ESS]\nssid=\\x00\\x00\n====\n\
              id=8\nlevel=x\nflags=[ESS]\nssid=b\n====\n\
              id=9\nlevel=-70\nflags=[ESS]\nssid=b\n====\n",
        );
        assert_eq!(
            page,
            ScanPage {
                found: vec![
                    AccessPoint {
                        ssid: ssid("a\nflags=[ESS]"),
                        dbm: -48,
                        security: Security::Password
                    },
                    AccessPoint {
                        ssid: ssid("b"),
                        dbm: -70,
                        security: Security::Open
                    },
                ],
                next: Some(10),
            }
        );
        let last = parse_scan(b"id=9\nlevel=-70\nflags=[ESS]\nssid=b\n####\n");
        assert_eq!((last.found.len(), last.next), (1, None));
        assert_eq!(parse_scan(b""), ScanPage::default());
        assert_eq!(parse_scan(b"FAIL\n"), ScanPage::default());
        // Cut in the middle of an entry: what is whole counts.
        let cut = parse_scan(b"id=1\nlevel=-5\nflags=[ESS]\nssid=a\n====\nid=2\nlevel=-5\nfl");
        assert_eq!((cut.found.len(), cut.next), (1, Some(3)));
        assert_eq!(scan_results(10), "BSS RANGE=10- MASK=0x21881");
    }

    #[test]
    fn the_protection_is_read_from_the_flags() {
        let read = |flags: &str| parse_flags(flags.as_bytes());
        for (flags, expected) in [
            ("[ESS]", Security::Open),
            ("[WPS][ESS]", Security::Open),
            ("[OWE-TRANS-OPEN][ESS]", Security::Open),
            ("[WPA2-PSK-CCMP][ESS]", Security::Password),
            ("[WPA-PSK-TKIP][ESS]", Security::Password),
            (
                "[WPA-PSK-CCMP+TKIP][WPA2-PSK-CCMP+TKIP][WPS][ESS]",
                Security::Password,
            ),
            ("[WPA2-PSK+SAE-CCMP][ESS]", Security::Password),
            ("[WPA2-SAE+PSK-CCMP][ESS]", Security::Password),
            ("[WPA2-EAP-CCMP][ESS]", Security::Unsupported),
            ("[WPA2-SAE-CCMP][ESS]", Security::Unsupported),
            ("[WPA2-PSK-SHA256-CCMP][ESS]", Security::Unsupported),
            ("[WEP][ESS]", Security::Unsupported),
            ("[OWE-TRANS][ESS]", Security::Unsupported),
            ("[WPA2-OWE-CCMP][ESS]", Security::Unsupported),
        ] {
            assert_eq!(read(flags), Some(expected), "{flags}");
        }
        assert_eq!(read("[WPA2-PSK-CCMP][IBSS]"), None);
        assert_eq!(read(""), None);
        assert_eq!(parse_flags(b"[ESS]\xff"), None);
    }

    #[test]
    fn a_name_on_several_access_points_is_one_row() {
        let ap = |name: &str, dbm, security| AccessPoint {
            ssid: ssid(name),
            dbm,
            security,
        };
        let row = |name: &str, level, security| WifiNetwork {
            ssid: ssid(name),
            level,
            security,
            mixed: name == "home",
            known: false,
        };
        assert_eq!(
            rows(vec![
                ap("far", -90, Security::Open),
                ap("home", -71, Security::Password),
                ap("home", -40, Security::Open),
                ap("cafe", -60, Security::Open),
                ap("bar", -60, Security::Unsupported),
            ]),
            [
                row("home", Level::Good, Security::Password),
                row("bar", Level::Good, Security::Unsupported),
                row("cafe", Level::Good, Security::Open),
                row("far", Level::Weak, Security::Open),
            ]
        );
        let kinds = [Security::Unsupported, Security::Open, Security::Password];
        for (i, first) in kinds.into_iter().enumerate() {
            for (j, second) in kinds.into_iter().enumerate() {
                // A third one like the first does not make them alike again.
                let row = &rows([first, second, first].map(|s| ap("x", -50, s)).into())[0];
                assert_eq!(row.mixed, i != j, "{first:?} {second:?}");
                assert_eq!(row.security, kinds[i.max(j)], "{first:?} {second:?}");
            }
        }
        assert_eq!([level(-61), level(-70)], [Level::Fair; 2]);
        assert_eq!(level(-71), Level::Weak);
        let crowd = (0..200).map(|i| ap(&format!("n{i}"), -i, Security::Open));
        let kept = rows(crowd.collect());
        assert_eq!(kept.len(), MAX_ROWS);
        assert_eq!(kept[0].ssid, ssid("n0"), "the best ones are kept");
    }

    #[test]
    fn known_networks_are_read_with_their_flags() {
        let reply = b"network id / ssid / bssid / flags\n\
            0\thome\tany\t[CURRENT]\n\
            1\ta\\tb [CURRENT]\tany\t[DISABLED]\n\
            2\t\tany\t\n\
            4\tcaf\\xc3\\xa9\tany\t[TEMP-DISABLED]\n";
        let known = |id, name: &str, current, enabled| Known {
            id,
            ssid: Ssid::new(name),
            current,
            enabled,
            held: id == 4,
        };
        let page = parse_known(reply);
        assert_eq!(
            page.networks,
            [
                known(0, "home", true, true),
                known(1, "a\tb [CURRENT]", false, false),
                known(2, "", false, true),
                known(4, "caf\u{e9}", false, true),
            ]
        );
        assert_eq!(page.after, None);

        let mut long = b"network id / ssid / bssid / flags\n".to_vec();
        for id in 0..200 {
            long.extend(format!("{id}\ta network name\tany\t[DISABLED]\n").bytes());
        }
        assert_eq!(parse_known(&long).after, Some(199));
        assert_eq!(parse_known(b"FAIL\n"), KnownPage::default());
    }

    #[test]
    fn the_status_counts_once_the_network_let_the_device_in() {
        let status = parse_status(
            b"bssid=02:00:00:00:00:01\nssid=caf\\xc3\\xa9\\nid=9\nid=2\nmode=station\n\
              wpa_state=COMPLETED\nip_address=192.0.2.7\naddress=02:00:00:00:00:02\n",
        );
        assert_eq!(
            status,
            Status {
                connected: Some((2, ssid("caf\u{e9}\nid=9"))),
                address: Some("192.0.2.7".parse().unwrap()),
                mac: Some(Mac([2, 0, 0, 0, 0, 2])),
            }
        );
        let trying = parse_status(b"ssid=home\nid=2\nwpa_state=4WAY_HANDSHAKE\n");
        assert_eq!(trying, Status::default());
        assert_eq!(parse_status(b"FAIL\n"), Status::default());
    }

    #[test]
    fn events_are_told_from_replies_and_read() {
        assert!(is_event(b"<3>CTRL-EVENT-SCAN-RESULTS "));
        assert!(is_event(b"IFNAME=wlan0 <3>CTRL-EVENT-SCAN-RESULTS "));
        assert!(!is_event(b"OK\n"));
        for (text, expected) in [
            (
                "<3>CTRL-EVENT-CONNECTED - Connection to 02:00:00:00:00:01 completed [id=12 id_str=]",
                Some(Event::Connected { id: 12 }),
            ),
            ("<3>CTRL-EVENT-CONNECTED - Connection to x completed", None),
            (
                "<3>CTRL-EVENT-DISCONNECTED bssid=02:00:00:00:00:01 reason=3",
                Some(Event::Disconnected),
            ),
            (
                "<3>CTRL-EVENT-SSID-TEMP-DISABLED id=3 ssid=\"my net\" auth_failures=1 duration=10 reason=WRONG_KEY",
                Some(Event::WrongPassword { id: 3 }),
            ),
            (
                "<3>CTRL-EVENT-SSID-TEMP-DISABLED id=3 ssid=\"id=1 reason=WRONG_KEY\" auth_failures=1 duration=10 reason=CONN_FAILED",
                Some(Event::Held { id: 3 }),
            ),
            (
                "<3>CTRL-EVENT-NETWORK-NOT-FOUND ",
                Some(Event::NetworkNotFound),
            ),
            ("<3>CTRL-EVENT-SCAN-RESULTS ", Some(Event::ScanDone)),
            (
                "IFNAME=wlan0 <3>CTRL-EVENT-SCAN-RESULTS",
                Some(Event::ScanDone),
            ),
            (
                "<3>CTRL-EVENT-SCAN-FAILED ret=-16 retry=1",
                Some(Event::ScanFailed),
            ),
            ("<3>CTRL-EVENT-TERMINATING ", Some(Event::Terminating)),
            ("<3>CTRL-EVENT-BSS-ADDED 34 02:00:00:00:00:01", None),
            ("<3", None),
            ("", None),
        ] {
            assert_eq!(parse_event(text.as_bytes()), expected, "{text}");
        }
    }

    #[test]
    fn short_replies_are_read() {
        assert!(is_ok(b"OK\n") && is_ok(b"OK"));
        assert!(!is_ok(b"FAIL\n") && !is_ok(b"OKAY") && !is_ok(b""));
        assert_eq!(added(b"17\n"), Some(17));
        assert_eq!(added(b"FAIL\n"), None);
    }
}
