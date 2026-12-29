//! What the About page tells of this device. The page reads it once, at the start.

use std::fs::File;
use std::io::{self, Read};
use std::path::Path;

use melosik_core::{About, Mac, kernel_text, system_version};

/// Enough to tell a version from another file, whatever the size of that one.
const READ_BYTES: u64 = 256;

/// `version_file` is `system.version_file` of the config, `kernel` the release and the machine
/// of the running one.
pub fn read(version_file: Option<&Path>, kernel: &(String, String), player_mac: Mac) -> About {
    About {
        app: env!("CARGO_PKG_VERSION").to_owned(),
        system: version_file.and_then(system),
        kernel: kernel_text(&kernel.0, &kernel.1),
        player_mac,
    }
}

pub(crate) fn system(file: &Path) -> Option<String> {
    let read = beginning(file);
    let version = match &read {
        Ok(content) => system_version(content).map_err(|e| e.to_string()),
        Err(e) => Err(e.to_string()),
    };
    version
        .inspect_err(|error| tracing::warn!(file = %file.display(), error, "no system version"))
        .ok()
        .map(str::to_owned)
}

fn beginning(file: &Path) -> io::Result<String> {
    let mut bytes = Vec::new();
    File::open(file)?.take(READ_BYTES).read_to_end(&mut bytes)?;
    // What is not UTF-8 becomes a character that is not printable for a version.
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::logged;

    fn system_of(content: Option<&[u8]>) -> (Option<String>, String) {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("version");
        if let Some(content) = content {
            std::fs::write(&file, content).unwrap();
        }
        logged(|| system(&file))
    }

    #[test]
    fn the_first_line_of_the_file_is_the_version() {
        let (version, log) = system_of(Some(b"0.1640.0\n"));
        assert_eq!((version.as_deref(), log.as_str()), (Some("0.1640.0"), ""));
    }

    #[test]
    fn a_file_without_a_version_gives_none_and_one_log_line() {
        let long = [b'1'; 100_000];
        for (content, why) in [
            (None, "No such file"),
            (Some(&b""[..]), "empty"),
            (Some(b"0.1\n0.2\n"), "more than one line"),
            (Some(b"0.1\x00"), "not printable"),
            (Some(b"\xff\xfe"), "not printable"),
            (Some(&long), "too long"),
        ] {
            let (version, log) = system_of(content);
            assert_eq!(version, None, "{why}");
            assert_eq!(log.lines().count(), 1, "{log}");
            assert!(log.contains("no system version"), "{log}");
            assert!(log.contains(why), "{log}");
        }
    }

    #[test]
    fn a_config_without_the_key_has_no_system_version() {
        let mac = Mac([2, 0, 0, 0, 0, 1]);
        let kernel = ("6.1.99".to_owned(), "armv7l".to_owned());
        let (about, log) = logged(|| read(None, &kernel, mac));
        let expected = About {
            app: env!("CARGO_PKG_VERSION").to_owned(),
            system: None,
            kernel: "Linux 6.1 · armv7".to_owned(),
            player_mac: mac,
        };
        assert_eq!((about, log.as_str()), (expected, ""));
    }
}
