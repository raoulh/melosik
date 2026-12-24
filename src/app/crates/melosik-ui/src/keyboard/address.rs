//! The address of a server as it is typed: an IPv4 address or a host name, and a port.

use std::net::Ipv4Addr;

use melosik_core::ServerAddress;

/// The HTTP port of LMS unless changed.
pub const DEFAULT_PORT: u16 = 9000;
/// RFC 1035, 2.3.4, without the trailing dot.
pub const HOST_MAX: usize = 253;
const LABEL_MAX: usize = 63;

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("not a valid address")]
pub struct BadAddress;

pub fn parse(text: &str) -> Result<ServerAddress, BadAddress> {
    let text = text.trim();
    let (host, port) = match text.split_once(':') {
        Some((host, port)) => (host, self::port(port)?),
        None => (text, DEFAULT_PORT),
    };
    if !is_host(host) {
        return Err(BadAddress);
    }
    Ok(ServerAddress {
        host: host.to_owned(),
        port,
    })
}

fn port(text: &str) -> Result<u16, BadAddress> {
    // `parse` alone takes a leading "+".
    if !text.bytes().all(|b| b.is_ascii_digit()) {
        return Err(BadAddress);
    }
    match text.parse() {
        Ok(0) | Err(_) => Err(BadAddress),
        Ok(port) => Ok(port),
    }
}

fn is_host(host: &str) -> bool {
    // A name never ends in a number: "192.168.1" is an address cut short, not a host.
    let last = host.rsplit('.').next().unwrap_or_default();
    if !last.is_empty() && last.bytes().all(|b| b.is_ascii_digit()) {
        return host.parse::<Ipv4Addr>().is_ok();
    }
    host.len() <= HOST_MAX && host.split('.').all(is_label)
}

/// RFC 1123, 2.1.
fn is_label(label: &str) -> bool {
    !label.is_empty()
        && label.len() <= LABEL_MAX
        && label
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        && !label.starts_with('-')
        && !label.ends_with('-')
}
