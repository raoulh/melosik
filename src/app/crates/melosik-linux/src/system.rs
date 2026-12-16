use std::io;
use std::path::Path;
use std::time::Duration;

/// The kernel's host name, the last fallback of the player name.
pub fn hostname() -> Option<String> {
    let uname = rustix::system::uname();
    let name = uname.nodename().to_string_lossy().trim().to_owned();
    (!name.is_empty()).then_some(name)
}

/// Time since boot, from `/proc/uptime`: the start-up milestones compare it across boots.
pub fn uptime() -> Option<Duration> {
    uptime_from(Path::new("/proc/uptime"))
}

fn uptime_from(path: &Path) -> Option<Duration> {
    let text = std::fs::read_to_string(path).ok()?;
    let secs: f64 = text.split_whitespace().next()?.parse().ok()?;
    Duration::try_from_secs_f64(secs).ok()
}

/// Moves the calling thread to `SCHED_FIFO` at `priority`. Without `CAP_SYS_NICE` or an
/// `RLIMIT_RTPRIO` that allows it, the kernel refuses with `EPERM`.
#[allow(unsafe_code)]
pub fn set_realtime(priority: u8) -> io::Result<()> {
    // SAFETY: an all-zero sched_param is valid on every libc; musl has more fields than glibc.
    let mut param: libc::sched_param = unsafe { std::mem::zeroed() };
    param.sched_priority = i32::from(priority);
    // SAFETY: pthread_self() names the calling thread, alive for the call; param outlives it.
    let rc = unsafe { libc::pthread_setschedparam(libc::pthread_self(), libc::SCHED_FIFO, &param) };
    if rc == 0 {
        Ok(())
    } else {
        Err(io::Error::from_raw_os_error(rc))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_host_name_is_not_empty() {
        assert!(hostname().is_some_and(|n| !n.is_empty()));
    }

    #[test]
    fn the_uptime_is_read_from_the_first_field() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("uptime");
        std::fs::write(&path, "12.50 40.00\n").unwrap();
        assert_eq!(uptime_from(&path), Some(Duration::from_millis(12_500)));
        std::fs::write(&path, "garbage").unwrap();
        assert_eq!(uptime_from(&path), None);
        std::fs::write(&path, "-1 0").unwrap();
        assert_eq!(uptime_from(&path), None);
        assert_eq!(uptime_from(&dir.path().join("none")), None);
        assert!(uptime().is_some());
    }

    #[test]
    fn priority_zero_is_not_a_realtime_priority() {
        // The kernel checks the range before the permission: EINVAL with or without CAP_SYS_NICE.
        let e = set_realtime(0).unwrap_err();
        assert_eq!(e.raw_os_error(), Some(libc::EINVAL));
    }
}
