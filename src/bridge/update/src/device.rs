//! What is on the USB bus, as sysfs shows it.

use std::fs;
use std::path::Path;

const BRIDGE_ID: (&str, &str) = ("1209", "0001");
/// 1209:0001 is a test identifier anyone may use: the names tell the bridge from the others.
const BRIDGE_NAMES: (&str, &str) = ("Melosik", "Melosik USB-I2S bridge");
const BOOTLOADER_ID: (&str, &str) = ("2e8a", "0003");

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bridge {
    /// Position on the bus, the same once the chip is in its bootloader.
    pub port: String,
    pub version: Option<String>,
    /// Name of its serial port under /dev.
    pub tty: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bootloader {
    pub port: String,
    pub bus: u8,
    pub address: u8,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Seen {
    pub bridges: Vec<Bridge>,
    pub bootloaders: Vec<Bootloader>,
}

/// `root` is /sys/bus/usb/devices. A device that leaves while it is read is not there.
pub fn scan(root: &Path) -> Seen {
    let mut ports: Vec<String> = fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| !name.contains(':'))
        .collect();
    ports.sort();
    let mut seen = Seen::default();
    for port in ports {
        let dir = root.join(&port);
        let read = |name: &str| {
            fs::read_to_string(dir.join(name))
                .ok()
                .map(|s| s.trim().to_owned())
        };
        let (Some(vendor), Some(product)) = (read("idVendor"), read("idProduct")) else {
            continue;
        };
        let id = (vendor.as_str(), product.as_str());
        if id == BRIDGE_ID {
            let names = (read("manufacturer"), read("product"));
            if (names.0.as_deref(), names.1.as_deref())
                == (Some(BRIDGE_NAMES.0), Some(BRIDGE_NAMES.1))
            {
                seen.bridges.push(Bridge {
                    version: read("serial").filter(|s| !s.is_empty()),
                    tty: tty(&dir, &port),
                    port,
                });
            }
        } else if id == BOOTLOADER_ID {
            let number = |name| read(name).and_then(|s| s.parse().ok());
            if let (Some(bus), Some(address)) = (number("busnum"), number("devnum")) {
                seen.bootloaders.push(Bootloader { port, bus, address });
            }
        }
    }
    seen
}

fn tty(dir: &Path, port: &str) -> Option<String> {
    let interface = format!("{port}:");
    fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter(|entry| entry.file_name().to_string_lossy().starts_with(&interface))
        .find_map(|entry| {
            let name = fs::read_dir(entry.path().join("tty"))
                .ok()?
                .flatten()
                .next()?;
            name.file_name().into_string().ok()
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::TempDir;

    fn device(root: &Path, port: &str, files: &[(&str, &str)]) {
        fs::create_dir_all(root.join(port)).unwrap();
        for (name, value) in files {
            fs::write(root.join(port).join(name), format!("{value}\n")).unwrap();
        }
    }

    const BRIDGE: [(&str, &str); 4] = [
        ("idVendor", "1209"),
        ("idProduct", "0001"),
        ("manufacturer", "Melosik"),
        ("product", "Melosik USB-I2S bridge"),
    ];

    #[test]
    fn looks_for_the_names_the_firmware_gives() {
        let firmware = include_str!("../../firmware/src/main.rs");
        for line in [
            format!("config.manufacturer = Some({:?});", BRIDGE_NAMES.0),
            format!("config.product = Some({:?});", BRIDGE_NAMES.1),
        ] {
            assert!(firmware.contains(&line), "{line}");
        }
    }

    #[test]
    fn finds_the_bridge_its_version_and_its_serial_port() {
        let root = TempDir::new("scan-bridge");
        device(
            root.path(),
            "usb1",
            &[("idVendor", "1d6b"), ("idProduct", "0002")],
        );
        device(root.path(), "1-1", &BRIDGE);
        device(root.path(), "1-1", &[("serial", "0.1.0+abc.grb")]);
        fs::create_dir_all(root.path().join("1-1/1-1:1.0")).unwrap();
        fs::create_dir_all(root.path().join("1-1/1-1:1.3/tty/ttyACM0")).unwrap();
        fs::create_dir_all(root.path().join("1-1:1.3")).unwrap();
        let seen = scan(root.path());
        assert_eq!(
            seen.bridges,
            [Bridge {
                port: "1-1".into(),
                version: Some("0.1.0+abc.grb".into()),
                tty: Some("ttyACM0".into()),
            }]
        );
        assert!(seen.bootloaders.is_empty());
    }

    #[test]
    fn a_bridge_without_serial_number_has_no_version() {
        let root = TempDir::new("scan-old");
        device(root.path(), "1-1", &BRIDGE);
        device(root.path(), "1-2", &BRIDGE);
        device(root.path(), "1-2", &[("serial", "")]);
        let seen = scan(root.path());
        assert_eq!(seen.bridges.len(), 2);
        assert!(
            seen.bridges
                .iter()
                .all(|b| b.version.is_none() && b.tty.is_none())
        );
    }

    #[test]
    fn leaves_another_device_with_the_same_identifier_alone() {
        let root = TempDir::new("scan-other");
        device(root.path(), "1-1", &BRIDGE);
        device(root.path(), "1-1", &[("product", "Something else")]);
        device(root.path(), "1-2", &BRIDGE);
        device(root.path(), "1-2", &[("manufacturer", "Someone")]);
        device(root.path(), "1-3", &BRIDGE[..2]);
        assert_eq!(scan(root.path()), Seen::default());
    }

    #[test]
    fn finds_the_bootloader() {
        let root = TempDir::new("scan-boot");
        let boot = [("idVendor", "2e8a"), ("idProduct", "0003")];
        device(root.path(), "1-1", &boot);
        device(root.path(), "1-1", &[("busnum", "1"), ("devnum", "12")]);
        device(root.path(), "1-2", &boot);
        assert_eq!(
            scan(root.path()).bootloaders,
            [Bootloader {
                port: "1-1".into(),
                bus: 1,
                address: 12,
            }]
        );
    }

    #[test]
    fn no_usb_at_all_is_an_empty_bus() {
        assert_eq!(scan(Path::new("/nonexistent")), Seen::default());
    }
}
