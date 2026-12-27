use crate::Mac;

pub const AUTHOR: &str = "raoulh";

/// Where the project is published, without the scheme the code of the About page adds.
pub const PROJECT: &str = "github.com/raoulh/melosik";

/// A version longer than this is a wrong file rather than a version.
const VERSION_CHARS: usize = 32;

/// What runs on this device, read once at the start.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct About {
    pub app: String,
    /// `None` on a system that names no version of its own.
    pub system: Option<String>,
    /// See [`kernel_text`].
    pub kernel: String,
    /// The MAC address LMS knows the player by, which is not always the one of an interface.
    pub player_mac: Mac,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum VersionError {
    #[error("empty")]
    Empty,
    #[error("more than one line")]
    SeveralLines,
    #[error("not printable")]
    NotPrintable,
    #[error("too long")]
    TooLong,
}

/// The version of the system, from the whole content of its version file.
pub fn system_version(content: &str) -> Result<&str, VersionError> {
    let version = content.trim();
    if version.is_empty() {
        Err(VersionError::Empty)
    } else if version.contains('\n') {
        Err(VersionError::SeveralLines)
    } else if !version.chars().all(|c| c == ' ' || c.is_ascii_graphic()) {
        Err(VersionError::NotPrintable)
    } else if version.len() > VERSION_CHARS {
        Err(VersionError::TooLong)
    } else {
        Ok(version)
    }
}

/// "Linux 6.1 · armv7", from the release and the machine of `uname`. The rest of a release is
/// the build of a vendor; a release that starts with no number is left out.
pub fn kernel_text(release: &str, machine: &str) -> String {
    let mut text = String::from("Linux");
    if let Some(version) = major_minor(release) {
        text.push(' ');
        text.push_str(version);
    }
    // The "l" is the little-endian of the kernel, in no name people give the architecture.
    let machine = match machine.trim() {
        "armv7l" => "armv7",
        "armv6l" => "armv6",
        machine => machine,
    };
    if !machine.is_empty() {
        text.push_str(" · ");
        text.push_str(machine);
    }
    text
}

fn major_minor(release: &str) -> Option<&str> {
    let digits = |s: &str| s.bytes().take_while(u8::is_ascii_digit).count();
    let major = digits(release);
    let rest = release.get(major..)?.strip_prefix('.')?;
    let minor = digits(rest);
    if major == 0 || minor == 0 {
        return None;
    }
    release.get(..major + 1 + minor)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_version_file_holds_one_printable_line() {
        assert_eq!(system_version("0.1.0\n"), Ok("0.1.0"));
        assert_eq!(system_version("  2026.12 rc1 \r\n\n"), Ok("2026.12 rc1"));
        assert_eq!(system_version("9"), Ok("9"));
        assert_eq!(system_version(""), Err(VersionError::Empty));
        assert_eq!(system_version(" \n\n"), Err(VersionError::Empty));
        assert_eq!(
            system_version("0.1\n0.2\n"),
            Err(VersionError::SeveralLines)
        );
        for hidden in ["0.1\u{7}", "0.1\t2", "0.1\u{202e}", "0,1é", "0.1\r0.2"] {
            let got = system_version(hidden);
            assert_eq!(got, Err(VersionError::NotPrintable), "{hidden:?}");
        }
    }

    #[test]
    fn a_long_version_is_not_one() {
        let longest = "1".repeat(VERSION_CHARS);
        assert_eq!(system_version(&longest), Ok(longest.as_str()));
        let longer = "1".repeat(VERSION_CHARS + 1);
        assert_eq!(system_version(&longer), Err(VersionError::TooLong));
    }

    #[test]
    fn the_kernel_shows_its_two_first_numbers() {
        for (release, machine, text) in [
            ("6.1.99", "armv7l", "Linux 6.1 · armv7"),
            ("5.10.160-rockchip-g1234", "aarch64", "Linux 5.10 · aarch64"),
            ("7.3.11-300.fc45.x86_64", "x86_64", "Linux 7.3 · x86_64"),
            ("6.12-rc3", "riscv64", "Linux 6.12 · riscv64"),
            ("6.1", "armv6l", "Linux 6.1 · armv6"),
        ] {
            assert_eq!(kernel_text(release, machine), text, "{release}");
        }
    }

    #[test]
    fn a_strange_kernel_says_only_what_is_known() {
        for release in ["", "next", "6", "6.", ".1", "v6.1", "6-1", "é.1"] {
            assert_eq!(kernel_text(release, "armv7l"), "Linux · armv7", "{release}");
        }
        assert_eq!(kernel_text("6.1.0", " "), "Linux 6.1");
        assert_eq!(kernel_text("", ""), "Linux");
    }
}
