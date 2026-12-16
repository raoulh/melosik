//! Test side of the LMS bench. The host script `bin/lib/lms_bench.sh` starts LMS and answers
//! requests written in the control folder; a test never starts a container itself.

use std::io;
use std::net::{TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};
use std::{env, fs, process, thread};

/// `host:port` of the LMS web server, as seen from the test container.
pub const ENV_LMS: &str = "MELOSIK_BENCH_LMS";
/// Control folder shared with the host script.
pub const ENV_CTL: &str = "MELOSIK_BENCH_CTL";

const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
const POLL: Duration = Duration::from_millis(100);

#[derive(Debug, thiserror::Error)]
pub enum BenchError {
    #[error("{0} is not set: the LMS bench is not up (bin/test <worktree> lms_bench starts it)")]
    MissingEnv(&'static str),
    #[error("{var}={value:?}: {reason}")]
    BadEnv {
        var: &'static str,
        value: String,
        reason: &'static str,
    },
    #[error("LMS at {addr} is unreachable: {source}")]
    Unreachable {
        addr: String,
        #[source]
        source: io::Error,
    },
    #[error("bench control folder: cannot {op} {}: {source}", path.display())]
    Io {
        op: &'static str,
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("bench request {request:?} failed: {reason}")]
    Request { request: String, reason: String },
    #[error("bench request {request:?}: no answer after {after:?}")]
    Timeout { request: String, after: Duration },
}

/// The LMS of the bench, checked reachable when built.
#[derive(Clone, Debug)]
pub struct LmsBench {
    host: String,
    port: u16,
    ctl: PathBuf,
}

impl LmsBench {
    /// Fails, never skips, when the bench is not up: a missing bench must turn the run red.
    pub fn from_env() -> Result<Self, BenchError> {
        Self::from_values(env::var(ENV_LMS).ok(), env::var(ENV_CTL).ok())
    }

    fn from_values(lms: Option<String>, ctl: Option<String>) -> Result<Self, BenchError> {
        let lms = lms.ok_or(BenchError::MissingEnv(ENV_LMS))?;
        let ctl = ctl.ok_or(BenchError::MissingEnv(ENV_CTL))?;
        let bad = |reason| BenchError::BadEnv {
            var: ENV_LMS,
            value: lms.clone(),
            reason,
        };
        let (host, port) = lms
            .rsplit_once(':')
            .ok_or_else(|| bad("expected host:port"))?;
        let port: u16 = port.parse().map_err(|_| bad("invalid port"))?;
        if host.is_empty() {
            return Err(bad("empty host"));
        }
        if !Path::new(&ctl).is_dir() {
            return Err(BenchError::BadEnv {
                var: ENV_CTL,
                value: ctl,
                reason: "not a directory",
            });
        }
        let unreachable = |source| BenchError::Unreachable {
            addr: lms.clone(),
            source,
        };
        let addr = (host, port)
            .to_socket_addrs()
            .map_err(unreachable)?
            .next()
            .ok_or_else(|| unreachable(io::ErrorKind::NotFound.into()))?;
        TcpStream::connect_timeout(&addr, CONNECT_TIMEOUT).map_err(unreachable)?;
        Ok(Self {
            host: host.to_owned(),
            port,
            ctl: ctl.into(),
        })
    }

    pub fn host(&self) -> &str {
        &self.host
    }

    pub fn http_port(&self) -> u16 {
        self.port
    }

    /// The control folder shared with the bench host; the captures are in its `cap` folder.
    pub fn ctl(&self) -> &Path {
        &self.ctl
    }

    /// Restarts the LMS container; returns once LMS answers and has its library again.
    pub fn restart_lms(&self, timeout: Duration) -> Result<(), BenchError> {
        self.request("restart-lms", timeout)
    }

    /// Writes `<id>.req` atomically, then waits for the host's `<id>.ok` or `<id>.err`.
    pub(crate) fn request(&self, line: &str, timeout: Duration) -> Result<(), BenchError> {
        static SEQ: AtomicU32 = AtomicU32::new(0);
        let id = format!("t{}-{}", process::id(), SEQ.fetch_add(1, Ordering::Relaxed));
        let path = |ext: &str| self.ctl.join(format!("{id}.{ext}"));
        let io = |op, path: PathBuf| move |source| BenchError::Io { op, path, source };
        fs::write(path("tmp"), line).map_err(io("write", path("tmp")))?;
        fs::rename(path("tmp"), path("req")).map_err(io("rename", path("tmp")))?;
        let deadline = Instant::now() + timeout;
        loop {
            for (ext, ok) in [("ok", true), ("err", false)] {
                match fs::read_to_string(path(ext)) {
                    Ok(reply) => {
                        let _ = fs::remove_file(path(ext));
                        return match ok {
                            true => Ok(()),
                            false => Err(BenchError::Request {
                                request: line.to_owned(),
                                reason: reply.trim().to_owned(),
                            }),
                        };
                    }
                    Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                    Err(e) => return Err(io("read", path(ext))(e)),
                }
            }
            if Instant::now() >= deadline {
                // Withdrawn if the host has not taken it yet; a taken request still runs and is
                // cleaned by `down`.
                let _ = fs::remove_file(path("req"));
                return Err(BenchError::Timeout {
                    request: line.to_owned(),
                    after: timeout,
                });
            }
            thread::sleep(POLL);
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::sync::atomic::AtomicBool;
    use std::sync::{Arc, Mutex};
    use std::thread::JoinHandle;

    pub(crate) fn temp_dir(tag: &str) -> PathBuf {
        static N: AtomicU32 = AtomicU32::new(0);
        let n = N.fetch_add(1, Ordering::Relaxed);
        let dir = env::temp_dir().join(format!("melosik-testkit-{}-{tag}-{n}", process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    pub(crate) fn bench(ctl: &Path) -> LmsBench {
        LmsBench {
            host: "lms".into(),
            port: 9000,
            ctl: ctl.to_owned(),
        }
    }

    /// Plays the host script: answers each request with `answer`, records the lines seen.
    pub(crate) struct Host {
        pub(crate) seen: Arc<Mutex<Vec<String>>>,
        stop: Arc<AtomicBool>,
        handle: Option<JoinHandle<()>>,
    }

    impl Host {
        pub(crate) fn start(
            ctl: &Path,
            answer: fn(&str) -> Option<(&'static str, String)>,
        ) -> Self {
            let (seen, stop) = (
                Arc::new(Mutex::new(Vec::new())),
                Arc::new(AtomicBool::new(false)),
            );
            let (s, st, ctl) = (seen.clone(), stop.clone(), ctl.to_owned());
            let handle = thread::spawn(move || {
                while !st.load(Ordering::Relaxed) {
                    for entry in fs::read_dir(&ctl).unwrap().flatten() {
                        let p = entry.path();
                        if p.extension().is_some_and(|e| e == "req") {
                            let line = fs::read_to_string(&p).unwrap();
                            fs::remove_file(&p).unwrap();
                            s.lock().unwrap().push(line.clone());
                            if let Some((ext, text)) = answer(&line) {
                                fs::write(p.with_extension(ext), text).unwrap();
                            }
                        }
                    }
                    thread::sleep(Duration::from_millis(5));
                }
            });
            Self {
                seen,
                stop,
                handle: Some(handle),
            }
        }

        pub(crate) fn lines(&self) -> Vec<String> {
            self.seen.lock().unwrap().clone()
        }
    }

    impl Drop for Host {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::Relaxed);
            if let Some(h) = self.handle.take() {
                h.join().unwrap();
            }
        }
    }

    fn some(s: &str) -> Option<String> {
        Some(s.to_owned())
    }

    #[test]
    fn missing_variables_are_errors() {
        let ctl = temp_dir("env");
        let ctl = ctl.to_str().map(str::to_owned);
        assert!(matches!(
            LmsBench::from_values(None, ctl),
            Err(BenchError::MissingEnv(ENV_LMS))
        ));
        assert!(matches!(
            LmsBench::from_values(some("lms:9000"), None),
            Err(BenchError::MissingEnv(ENV_CTL))
        ));
    }

    #[test]
    fn from_env_fails_without_the_bench() {
        if env::var_os(ENV_LMS).is_none() {
            let err = LmsBench::from_env().unwrap_err();
            assert!(err.to_string().contains("lms_bench"), "{err}");
        }
    }

    #[test]
    fn malformed_variables_name_the_variable() {
        let ctl = temp_dir("bad");
        let c = ctl.to_str().map(str::to_owned);
        for lms in ["lms", "lms:port", "lms:70000", ":9000"] {
            match LmsBench::from_values(some(lms), c.clone()) {
                Err(BenchError::BadEnv { var, value, .. }) => {
                    assert_eq!((var, value.as_str()), (ENV_LMS, lms));
                }
                other => panic!("{lms}: {other:?}"),
            }
        }
        let file = ctl.join("file");
        fs::write(&file, "").unwrap();
        let err = LmsBench::from_values(some("lms:9000"), file.to_str().map(str::to_owned));
        assert!(
            matches!(err, Err(BenchError::BadEnv { var: ENV_CTL, .. })),
            "{err:?}"
        );
    }

    #[test]
    fn closed_port_is_unreachable() {
        let ctl = temp_dir("closed");
        let port = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let err = LmsBench::from_values(
            some(&format!("127.0.0.1:{port}")),
            ctl.to_str().map(str::to_owned),
        );
        assert!(
            matches!(err, Err(BenchError::Unreachable { .. })),
            "{err:?}"
        );
        let err =
            LmsBench::from_values(some("bench.invalid:9000"), ctl.to_str().map(str::to_owned));
        assert!(
            matches!(err, Err(BenchError::Unreachable { .. })),
            "{err:?}"
        );
    }

    #[test]
    fn open_port_gives_the_bench() {
        let ctl = temp_dir("open");
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let bench = LmsBench::from_values(
            some(&format!("127.0.0.1:{port}")),
            ctl.to_str().map(str::to_owned),
        )
        .unwrap();
        assert_eq!((bench.host(), bench.http_port()), ("127.0.0.1", port));
    }

    #[test]
    fn restart_sends_the_fixed_request() {
        let ctl = temp_dir("restart");
        let host = Host::start(&ctl, |_| Some(("ok", "ok\n".into())));
        bench(&ctl).restart_lms(Duration::from_secs(10)).unwrap();
        assert_eq!(host.lines(), ["restart-lms"]);
        drop(host);
        assert_eq!(fs::read_dir(&ctl).unwrap().count(), 0, "reply left behind");
    }

    #[test]
    fn error_reply_carries_the_host_reason() {
        let ctl = temp_dir("err");
        let _host = Host::start(&ctl, |_| Some(("err", "refused: unknown request\n".into())));
        match bench(&ctl).request("pause", Duration::from_secs(10)) {
            Err(BenchError::Request { request, reason }) => {
                assert_eq!(
                    (request.as_str(), reason.as_str()),
                    ("pause", "refused: unknown request")
                );
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn no_answer_times_out_and_withdraws_the_request() {
        let ctl = temp_dir("timeout");
        let err = bench(&ctl)
            .request("restart-lms", Duration::ZERO)
            .unwrap_err();
        assert!(
            matches!(
                err,
                BenchError::Timeout {
                    after: Duration::ZERO,
                    ..
                }
            ),
            "{err:?}"
        );
        assert_eq!(fs::read_dir(&ctl).unwrap().count(), 0);
        let err = bench(&ctl)
            .request("restart-lms", Duration::from_millis(150))
            .unwrap_err();
        assert!(err.to_string().contains("no answer"), "{err}");
    }

    #[test]
    fn missing_folder_is_an_io_error() {
        let ctl = temp_dir("gone").join("absent");
        let err = bench(&ctl)
            .request("restart-lms", Duration::ZERO)
            .unwrap_err();
        assert!(
            matches!(&err, BenchError::Io { op: "write", path, .. } if path.starts_with(&ctl)),
            "{err:?}"
        );
    }

    #[test]
    fn unreadable_reply_is_an_io_error() {
        let ctl = temp_dir("dir-reply");
        let dir = ctl.clone();
        // A folder as the reply: reading it fails with another error than NotFound.
        thread::spawn(move || {
            for _ in 0..2000 {
                for e in fs::read_dir(&dir).unwrap().flatten() {
                    let name = e.file_name().to_string_lossy().into_owned();
                    if let Some(stem) = name.strip_suffix(".req") {
                        fs::create_dir(dir.join(format!("{stem}.ok"))).unwrap();
                        return;
                    }
                }
                thread::sleep(Duration::from_millis(1));
            }
        });
        let err = bench(&ctl)
            .request("restart-lms", Duration::from_secs(5))
            .unwrap_err();
        assert!(
            matches!(&err, BenchError::Io { op: "read", path, .. }
                if path.extension().is_some_and(|e| e == "ok")),
            "{err:?}"
        );
        assert!(err.to_string().contains("cannot read"), "{err}");
    }
}
