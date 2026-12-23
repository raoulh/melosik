//! The state of a wired interface: its cable from sysfs, its IPv4 address from the kernel.

use std::io;
use std::net::{IpAddr, Ipv4Addr, UdpSocket};
use std::os::fd::AsRawFd;
use std::path::{Path, PathBuf};

use melosik_core::Wired;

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
        }
    }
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
    use std::fs;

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
        assert_eq!(wired.read(), Wired::Connected { address });
    }

    #[test]
    fn a_cable_without_an_address_is_connected_without_one() {
        let class = tempfile::tempdir().unwrap();
        for name in ["melosik-none", "a-name-longer-than-the-kernel-takes"] {
            fs::create_dir(class.path().join(name)).unwrap();
            fs::write(class.path().join(name).join("carrier"), "1\n").unwrap();
            let wired = WiredInterface::new(class.path(), name);
            assert_eq!(wired.read(), Wired::Connected { address: None });
        }
        assert_eq!(
            ipv4_address("melosik-none").unwrap_err().raw_os_error(),
            Some(libc::ENODEV)
        );
    }
}
