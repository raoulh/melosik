use std::io;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

use rustix::process::{Resource, Rlimit, getrlimit, setrlimit};

/// The kernel's host name, the last fallback of the player name.
pub fn hostname() -> Option<String> {
    let uname = rustix::system::uname();
    let name = uname.nodename().to_string_lossy().trim().to_owned();
    (!name.is_empty()).then_some(name)
}

/// The release and the machine of the running kernel.
pub fn kernel() -> (String, String) {
    let uname = rustix::system::uname();
    let text = |field: &std::ffi::CStr| field.to_string_lossy().into_owned();
    (text(uname.release()), text(uname.machine()))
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

/// CPU time a real-time thread may use without blocking (`RLIMIT_RTTIME`): past the soft limit
/// it gets `SIGXCPU`, past the hard one `SIGKILL`. Per process, inherited by its children.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RealtimeCpu {
    /// `None` when unlimited, as `hard`.
    pub soft: Option<Duration>,
    pub hard: Option<Duration>,
}

impl RealtimeCpu {
    pub fn current() -> Self {
        let now = getrlimit(Resource::Rttime);
        Self {
            soft: now.current.map(Duration::from_micros),
            hard: now.maximum.map(Duration::from_micros),
        }
    }

    /// Makes the program that `command` starts run with this limit instead of the one of this
    /// process. The child fails to start if its hard limit was lowered below this one.
    #[allow(unsafe_code)]
    pub fn give_to(self, command: &mut Command) {
        let limit = self.rlimit();
        // SAFETY: the closure runs between fork and exec, where only async-signal-safe calls
        // are allowed: it is one system call on copied integers, and its error does not allocate.
        unsafe {
            command.pre_exec(move || setrlimit(Resource::Rttime, limit).map_err(io::Error::from));
        }
    }

    fn rlimit(self) -> Rlimit {
        let micros = |d: Duration| u64::try_from(d.as_micros()).unwrap_or(u64::MAX);
        Rlimit {
            current: self.soft.map(micros),
            maximum: self.hard.map(micros),
        }
    }
}

/// Lowers the soft limit of [`RealtimeCpu`] to `soft`, so that a spinning `SCHED_FIFO` thread
/// ends the process instead of starving the core: `SIGXCPU` does it alone, as nothing here
/// handles it. The hard limit stays: once lowered, a child without `CAP_SYS_RESOURCE` could
/// not get the original limit back.
pub fn limit_realtime_cpu(soft: Duration) -> io::Result<()> {
    let hard = RealtimeCpu::current().hard;
    let soft = Some(hard.map_or(soft, |hard| soft.min(hard)));
    setrlimit(Resource::Rttime, RealtimeCpu { soft, hard }.rlimit()).map_err(io::Error::from)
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
    fn the_kernel_names_its_release_and_its_machine() {
        let (release, machine) = kernel();
        assert!(release.starts_with(|c: char| c.is_ascii_digit()));
        // Not the name of the target: a 32-bit build may run on a 64-bit kernel.
        assert!(!machine.is_empty());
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

    /// What `/proc` says of a program started through `command`, in the kernel's own words.
    fn limit_of(mut command: Command) -> Vec<String> {
        let out = command.arg("/proc/self/limits").output().unwrap();
        let text = String::from_utf8(out.stdout).unwrap();
        let line = text.lines().find(|l| l.starts_with("Max realtime timeout"));
        let values = line.unwrap().trim_start_matches("Max realtime timeout");
        values.split_whitespace().map(str::to_owned).collect()
    }

    #[test]
    fn a_child_gets_back_the_real_time_cpu_limit_that_this_process_lowered() {
        let original = RealtimeCpu::current();
        let started_with = limit_of(Command::new("cat"));
        limit_realtime_cpu(Duration::from_millis(500)).unwrap();
        let lowered = RealtimeCpu {
            soft: Some(Duration::from_millis(500)),
            hard: original.hard,
        };
        assert_eq!(RealtimeCpu::current(), lowered);
        assert_eq!(limit_of(Command::new("cat"))[0], "500000");
        let mut child = Command::new("cat");
        original.give_to(&mut child);
        assert_eq!(limit_of(child), started_with);
        assert_eq!(RealtimeCpu::current(), lowered);
    }

    #[test]
    fn priority_zero_is_not_a_realtime_priority() {
        // The kernel checks the range before the permission: EINVAL with or without CAP_SYS_NICE.
        let e = set_realtime(0).unwrap_err();
        assert_eq!(e.raw_os_error(), Some(libc::EINVAL));
    }
}
