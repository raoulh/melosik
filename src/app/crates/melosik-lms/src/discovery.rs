//! LMS discovery on UDP 3483: a request `e` followed by TLVs (4-byte tag, 1-byte length,
//! value), answered by `E` and the TLVs the server could fill.

pub const DISCOVERY_PORT: u16 = 3483;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ServerInfo {
    pub name: String,
    /// Address announced by the server; empty when it does not know it: use the sender's.
    pub ip: String,
    pub http_port: u16,
    pub version: String,
    pub uuid: String,
}

pub fn request() -> Vec<u8> {
    let mut out = vec![b'e'];
    for tag in [b"NAME", b"IPAD", b"JSON", b"VERS", b"UUID"] {
        out.extend_from_slice(tag);
        out.push(0);
    }
    out
}

/// `None` for a packet that is not a discovery reply or gives no HTTP port.
pub fn parse(packet: &[u8]) -> Option<ServerInfo> {
    let mut rest = packet.strip_prefix(b"E")?;
    let mut info = ServerInfo::default();
    while !rest.is_empty() {
        let (tag, after) = rest.split_at_checked(4)?;
        let (&len, after) = after.split_first()?;
        let (value, after) = after.split_at_checked(usize::from(len))?;
        let text = String::from_utf8_lossy(value).into_owned();
        match tag {
            b"NAME" => info.name = text,
            b"IPAD" => info.ip = text,
            b"JSON" => info.http_port = text.trim().parse().ok()?,
            b"VERS" => info.version = text,
            b"UUID" => info.uuid = text,
            _ => {}
        }
        rest = after;
    }
    (info.http_port != 0).then_some(info)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tlv(tag: &[u8; 4], v: &[u8]) -> Vec<u8> {
        let mut out = tag.to_vec();
        out.push(u8::try_from(v.len()).unwrap());
        out.extend_from_slice(v);
        out
    }

    #[test]
    fn request_asks_for_every_field() {
        assert_eq!(request(), b"eNAME\0IPAD\0JSON\0VERS\0UUID\0");
    }

    #[test]
    fn reply_is_decoded() {
        let mut p = b"E".to_vec();
        for (t, v) in [
            (b"NAME", &b"Salon"[..]),
            (b"JSON", b"9000"),
            (b"VERS", b"9.1.2"),
            (b"UUID", b"ab-cd"),
            (b"XTRA", b"?"),
        ] {
            p.extend(tlv(t, v));
        }
        let info = parse(&p).unwrap();
        assert_eq!(
            info,
            ServerInfo {
                name: "Salon".into(),
                ip: String::new(),
                http_port: 9000,
                version: "9.1.2".into(),
                uuid: "ab-cd".into()
            }
        );
        p.extend(tlv(b"IPAD", b"10.0.0.2"));
        assert_eq!(parse(&p).unwrap().ip, "10.0.0.2");
    }

    #[test]
    fn invalid_replies_are_rejected() {
        assert_eq!(parse(b""), None);
        assert_eq!(parse(b"eNAME\0"), None);
        assert_eq!(parse(b"E"), None);
        assert_eq!(parse(b"ENAM"), None);
        assert_eq!(parse(b"ENAME"), None);
        assert_eq!(parse(b"ENAME\x05ab"), None);
        assert_eq!(
            parse(&[b"E".to_vec(), tlv(b"JSON", b"http")].concat()),
            None
        );
    }
}
