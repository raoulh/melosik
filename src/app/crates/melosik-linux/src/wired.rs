//! The state of a wired interface: its cable from sysfs, its IPv4 address from the kernel. And
//! the interface a computer that manages its network by itself uses, whichever it is.

use std::fs;
use std::io;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, UdpSocket};
use std::os::fd::AsRawFd;
use std::path::{Path, PathBuf};

use melosik_core::{Host, Mac, Wired};

use crate::sysfs::read_number;

pub struct WiredInterface {
    folder: PathBuf,
    name: String,
}

impl WiredInterface {
    /// `class` is [`crate::NET_CLASS`]; `name` comes from the config.
    pub fn new(class: &Path, name: &str) -> Self {
        Self {
            folder: class.join(name),
            name: name.to_owned(),
        }
    }

    /// Two short reads in the kernel, no wait on the network.
    pub fn read(&self) -> Wired {
        if !self.folder.is_dir() {
            return Wired::Absent;
        }
        // The read fails with EINVAL while the interface is down: no cable is in use then.
        if read_number::<u8>(&self.folder.join("carrier")).unwrap_or(0) == 0 {
            return Wired::NoCable;
        }
        Wired::Connected {
            address: ipv4_address(&self.name).ok().map(IpAddr::V4),
            mac: mac(&self.folder),
        }
    }
}

/// `None` for an interface without one of its own: a tunnel, the loopback.
fn mac(folder: &Path) -> Option<Mac> {
    let text = fs::read_to_string(folder.join("address")).ok()?;
    let mac = text.trim().parse().ok()?;
    (mac != Mac([0; 6])).then_some(mac)
}

/// The interface behind the default route, or `None` without one: the first address found would
/// often be the one of a bridge or of a container.
pub fn host(class: &Path) -> Option<Host> {
    Some(host_from(class, first_source(source_address)?))
}

/// IPv4 first, then IPv6 for a network that has nothing else. The destinations are ones kept
/// for documentation (RFC 5737, RFC 3849).
fn first_source(source: impl FnMut(IpAddr) -> Option<IpAddr>) -> Option<IpAddr> {
    let v4 = Ipv4Addr::new(192, 0, 2, 1);
    let v6 = Ipv6Addr::new(0x2001, 0xdb8, 0, 0, 0, 0, 0, 1);
    let mut usable = [IpAddr::V4(v4), IpAddr::V6(v6)]
        .into_iter()
        .filter_map(source)
        .filter(|address| !address.is_loopback() && !address.is_unspecified());
    usable.next()
}

fn host_from(class: &Path, address: IpAddr) -> Host {
    // The kernel only tells the IPv4 address of an interface by its name.
    let folder = match address {
        IpAddr::V4(address) => interface_of(class, address),
        IpAddr::V6(_) => None,
    };
    Host {
        address,
        mac: folder.and_then(|folder| mac(&folder)),
    }
}

fn interface_of(class: &Path, address: Ipv4Addr) -> Option<PathBuf> {
    let mut entries = fs::read_dir(class).ok()?.flatten();
    let found = entries.find(|entry| {
        let name = entry.file_name();
        name.to_str().and_then(|name| ipv4_address(name).ok()) == Some(address)
    })?;
    Some(found.path())
}

/// Connecting a UDP socket sends nothing: the kernel only picks the route, and with it the
/// address to send from.
fn source_address(to: IpAddr) -> Option<IpAddr> {
    let any: IpAddr = match to {
        IpAddr::V4(_) => Ipv4Addr::UNSPECIFIED.into(),
        IpAddr::V6(_) => Ipv6Addr::UNSPECIFIED.into(),
    };
    let socket = UdpSocket::bind((any, 0)).ok()?;
    socket.connect((to, 9)).ok()?;
    Some(socket.local_addr().ok()?.ip())
}

/// `EADDRNOTAVAIL` when the interface has no IPv4 address yet.
#[allow(unsafe_code)]
fn ipv4_address(name: &str) -> io::Result<Ipv4Addr> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))?;
    // SAFETY: an all-zero ifreq is valid: integers, and an empty name.
    let mut request: libc::ifreq = unsafe { std::mem::zeroed() };
    // One byte stays zero, as the kernel reads a string.
    if name.len() >= request.ifr_name.len() {
        return Err(io::Error::from(io::ErrorKind::InvalidInput));
    }
    for (to, from) in request.ifr_name.iter_mut().zip(name.bytes()) {
        *to = from as libc::c_char;
    }
    // SAFETY: SIOCGIFADDR reads the name and writes an address into the same ifreq, which
    // outlives the call; the descriptor is open until `socket` is dropped.
    let rc = unsafe { libc::ioctl(socket.as_raw_fd(), libc::SIOCGIFADDR as _, &mut request) };
    if rc != 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: the call succeeded on an AF_INET socket: the kernel wrote a sockaddr_in, which
    // fits in the union; read_unaligned because the union only promises the alignment of
    // sockaddr.
    let address: libc::sockaddr_in =
        unsafe { std::ptr::read_unaligned((&raw const request.ifr_ifru.ifru_addr).cast()) };
    Ok(Ipv4Addr::from(u32::from_be(address.sin_addr.s_addr)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cable_and_the_address_are_read() {
        let class = tempfile::tempdir().unwrap();
        // The loopback interface has an address on every host; its cable is the fake one.
        let wired = WiredInterface::new(class.path(), "lo");
        assert_eq!(wired.read(), Wired::Absent);
        fs::create_dir(class.path().join("lo")).unwrap();
        assert_eq!(wired.read(), Wired::NoCable, "interface down");
        let carrier = class.path().join("lo/carrier");
        fs::write(&carrier, "0\n").unwrap();
        assert_eq!(wired.read(), Wired::NoCable);
        fs::write(&carrier, "1\n").unwrap();
        let address = Some(IpAddr::V4(Ipv4Addr::LOCALHOST));
        let connected = |mac| Wired::Connected { address, mac };
        assert_eq!(wired.read(), connected(None));
        let own = class.path().join("lo/address");
        fs::write(&own, "02:00:00:00:00:07\n").unwrap();
        assert_eq!(wired.read(), connected(Some(Mac([2, 0, 0, 0, 0, 7]))));
        fs::write(&own, "00:00:00:00:00:00\n").unwrap();
        assert_eq!(wired.read(), connected(None), "loopback");
        fs::write(&own, "none\n").unwrap();
        assert_eq!(wired.read(), connected(None));
    }

    #[test]
    fn the_interface_of_an_address_gives_its_mac() {
        let class = tempfile::tempdir().unwrap();
        let localhost = Ipv4Addr::LOCALHOST;
        assert_eq!(interface_of(class.path(), localhost), None);
        assert_eq!(interface_of(&class.path().join("none"), localhost), None);
        for name in ["melosik-none", "lo"] {
            fs::create_dir(class.path().join(name)).unwrap();
        }
        let lo = class.path().join("lo");
        assert_eq!(interface_of(class.path(), localhost), Some(lo));
    }

    #[test]
    fn a_computer_shows_the_address_it_sends_from() {
        let class = tempfile::tempdir().unwrap();
        for address in ["192.0.2.20", "2001:db8::20"] {
            let address = address.parse().unwrap();
            let shown = Host { address, mac: None };
            assert_eq!(host_from(class.path(), address), shown);
        }
        let loopback = IpAddr::V4(Ipv4Addr::LOCALHOST);
        assert_eq!(source_address(loopback), Some(loopback));
        // A build host has a default route or none, in each family: all are right.
        let _ = source_address(Ipv6Addr::LOCALHOST.into());
        let here = host(class.path());
        assert!(here.is_none_or(|host| !host.address.is_loopback()));
    }

    #[test]
    fn a_network_without_ipv4_gives_the_ipv6_address() {
        let v4: IpAddr = "192.0.2.20".parse().unwrap();
        let v6: IpAddr = "2001:db8::20".parse().unwrap();
        let both = |to: IpAddr| Some(if to.is_ipv4() { v4 } else { v6 });
        assert_eq!(first_source(both), Some(v4));
        let only_v6 = |to: IpAddr| to.is_ipv6().then_some(v6);
        assert_eq!(first_source(only_v6), Some(v6));
        for useless in [Ipv4Addr::LOCALHOST, Ipv4Addr::UNSPECIFIED] {
            let route = |to: IpAddr| Some(if to.is_ipv4() { useless.into() } else { v6 });
            assert_eq!(first_source(route), Some(v6), "{useless}");
        }
        assert_eq!(first_source(|_| None), None);
    }

    #[test]
    fn a_cable_without_an_address_is_connected_without_one() {
        let class = tempfile::tempdir().unwrap();
        for name in ["melosik-none", "a-name-longer-than-the-kernel-takes"] {
            fs::create_dir(class.path().join(name)).unwrap();
            fs::write(class.path().join(name).join("carrier"), "1\n").unwrap();
            let wired = WiredInterface::new(class.path(), name);
            let connected = Wired::Connected {
                address: None,
                mac: None,
            };
            assert_eq!(wired.read(), connected);
        }
        assert_eq!(
            ipv4_address("melosik-none").unwrap_err().raw_os_error(),
            Some(libc::ENODEV)
        );
    }
}
