//! What this process uses of the machine, from `/proc/self`.

use std::fs::read_to_string;
use std::path::Path;
use std::time::Duration;

/// `USER_HZ`, the unit of the times in `/proc`: fixed by the kernel interface on x86 and Arm,
/// whatever the tick of the kernel itself.
const TICKS_PER_SECOND: u64 = 100;

/// A value is `None` when its file is missing, unreadable or in another form.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Usage {
    /// CPU time since the start of the process, all threads together.
    pub cpu: Option<Duration>,
    pub rss_kib: Option<u64>,
    pub rss_peak_kib: Option<u64>,
}

pub fn usage() -> Usage {
    usage_from(Path::new("/proc/self"))
}

fn usage_from(dir: &Path) -> Usage {
    let status = read_to_string(dir.join("status")).unwrap_or_default();
    Usage {
        cpu: read_to_string(dir.join("stat"))
            .ok()
            .and_then(|stat| cpu_time(&stat)),
        rss_kib: kib(&status, "VmRSS:"),
        rss_peak_kib: kib(&status, "VmHWM:"),
    }
}

fn cpu_time(stat: &str) -> Option<Duration> {
    // The name of the program comes before, in brackets, and may hold spaces and brackets.
    let (_, fields) = stat.rsplit_once(')')?;
    let mut times = fields.split_whitespace().skip(11);
    let user: u64 = times.next()?.parse().ok()?;
    let system: u64 = times.next()?.parse().ok()?;
    let ticks = user.checked_add(system)?;
    ticks
        .checked_mul(1000 / TICKS_PER_SECOND)
        .map(Duration::from_millis)
}

fn kib(status: &str, name: &str) -> Option<u64> {
    let value = status.lines().find_map(|line| line.strip_prefix(name))?;
    value.trim().strip_suffix("kB")?.trim().parse().ok()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    const STAT: &str = "1234 (melosik) S 1 1234 1234 0 -1 4194560 5210 0 12 0 731 269 40 50 20 0 9 \
                        0 512 268435456 10240 18446744073709551615 1 1 0 0 0 0\n";
    const STATUS: &str = "Name:\tmelosik\nVmPeak:\t  262144 kB\nVmSize:\t  262100 kB\n\
                          VmHWM:\t   45678 kB\nVmRSS:\t   40960 kB\nRssAnon:\t   20000 kB\n";

    fn usage_of(stat: &str, status: &str) -> Usage {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("stat"), stat).unwrap();
        std::fs::write(dir.path().join("status"), status).unwrap();
        usage_from(dir.path())
    }

    #[test]
    fn the_time_and_the_memory_are_read() {
        // 731 + 269 ticks; the 40 and 50 that follow are those of the children.
        let wanted = Usage {
            cpu: Some(Duration::from_secs(10)),
            rss_kib: Some(40_960),
            rss_peak_kib: Some(45_678),
        };
        assert_eq!(usage_of(STAT, STATUS), wanted);
        let odd_name = STAT.replace("(melosik)", "(a) S 1 (b)");
        assert_eq!(usage_of(&odd_name, STATUS), wanted);
    }

    #[test]
    fn a_missing_file_only_loses_its_own_values() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(usage_from(dir.path()), Usage::default());
        std::fs::write(dir.path().join("stat"), STAT).unwrap();
        let usage = usage_from(dir.path());
        assert_eq!((usage.cpu.is_some(), usage.rss_kib), (true, None));
        std::fs::remove_file(dir.path().join("stat")).unwrap();
        std::fs::write(dir.path().join("status"), STATUS).unwrap();
        let usage = usage_from(dir.path());
        assert_eq!((usage.cpu, usage.rss_kib), (None, Some(40_960)));
    }

    #[test]
    fn an_unreadable_file_gives_nothing() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("stat")).unwrap();
        std::fs::create_dir(dir.path().join("status")).unwrap();
        assert_eq!(usage_from(dir.path()), Usage::default());
    }

    #[test]
    fn a_file_in_another_form_gives_nothing() {
        let last = u64::MAX.to_string();
        for stat in [
            "",
            "1234 (melosik",
            "1234 (melosik) S 1 2 3",
            &STAT.replace("731", "-1"),
            &STAT.replace("269", "x"),
            &STAT.replace("731", &last),
            &STAT.replace("731", "18446744073709551000"),
        ] {
            assert_eq!(usage_of(stat, "").cpu, None, "{stat}");
        }
        for status in [
            "VmRSS:\t 12 MB\n",
            "VmRSS:\n",
            "VmRSS:\t kB\n",
            "Rss: 1 kB\n",
        ] {
            assert_eq!(usage_of("", status).rss_kib, None, "{status}");
        }
    }

    #[test]
    fn this_process_has_some() {
        let usage = usage();
        assert!(usage.cpu.is_some() && usage.rss_peak_kib >= usage.rss_kib);
        assert!(usage.rss_kib > Some(0));
    }
}
