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

/// Caps the CPU time a real-time thread may use without blocking: past `soft` it gets
/// `SIGXCPU`, past `hard` `SIGKILL`, so a spinning `SCHED_FIFO` thread ends the process
/// instead of starving the core. The limit is per process and only counts real-time threads.
/// A hard limit already lower is kept: raising it needs `CAP_SYS_RESOURCE`.
pub fn limit_realtime_cpu(soft: Duration, hard: Duration) -> io::Result<()> {
    use rustix::process::{Resource, Rlimit, getrlimit, setrlimit};
    let micros = |d: Duration| u64::try_from(d.as_micros()).unwrap_or(u64::MAX);
    let maximum = match getrlimit(Resource::Rttime).maximum {
        Some(now) => now.min(micros(hard)),
        None => micros(hard),
    };
    let current = Some(micros(soft).min(maximum));
    setrlimit(
        Resource::Rttime,
        Rlimit {
            current,
            maximum: Some(maximum),
        },
    )
    .map_err(io::Error::from)
}

/// The soft limit of [`limit_realtime_cpu`]; `None` when unlimited.
pub fn realtime_cpu_limit() -> Option<Duration> {
    use rustix::process::{Resource, getrlimit};
    getrlimit(Resource::Rttime)
        .current
        .map(Duration::from_micros)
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

/// Sets the nice value of the calling thread. On Linux the nice value belongs to the thread,
/// and `PRIO_PROCESS` with no pid names the caller only. Lowering it needs `CAP_SYS_NICE`.
pub fn set_nice(nice: i32) -> io::Result<()> {
    rustix::process::setpriority_process(None, nice)?;
    Ok(())
}

/// The nice value of the calling thread.
pub fn nice() -> io::Result<i32> {
    Ok(rustix::process::getpriority_process(None)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nice_applies_to_the_calling_thread_only() {
        let before = nice().unwrap();
        if before >= 19 {
            eprintln!("skipped: the test already runs at nice {before}, nothing to raise");
            return;
        }
        let raised = (before + 3).min(19);
        let inside = std::thread::spawn(move || {
            set_nice(raised).unwrap();
            nice().unwrap()
        })
        .join()
        .unwrap();
        assert_eq!(inside, raised);
        assert_eq!(nice().unwrap(), before);
    }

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
    fn the_real_time_cpu_limit_is_set_below_its_hard_limit() {
        use rustix::process::{Resource, getrlimit};
        limit_realtime_cpu(Duration::from_millis(500), Duration::from_secs(1)).unwrap();
        assert_eq!(realtime_cpu_limit(), Some(Duration::from_millis(500)));
        assert_eq!(getrlimit(Resource::Rttime).maximum, Some(1_000_000));
        // A soft limit above the hard one is brought down to it; the hard limit never rises.
        limit_realtime_cpu(Duration::from_secs(5), Duration::from_secs(2)).unwrap();
        let set = getrlimit(Resource::Rttime);
        assert_eq!(
            (set.current, set.maximum),
            (Some(1_000_000), Some(1_000_000))
        );
    }

    #[test]
    fn priority_zero_is_not_a_realtime_priority() {
        // The kernel checks the range before the permission: EINVAL with or without CAP_SYS_NICE.
        let e = set_realtime(0).unwrap_err();
        assert_eq!(e.raw_os_error(), Some(libc::EINVAL));
    }
}
