//! The file of `--ready-file`: there while the app runs, gone as soon as it decides to end.
//! Unlike the log, it says so whatever the level, the filter and the format. Contract:
//! architecture.md, "Watchdog and app alive".

use std::fs::{self, File};
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};

use tokio::signal::unix::{SignalKind, signal};

/// Without a path, every method does nothing.
#[derive(Debug, Default)]
pub struct ReadyFile {
    path: Option<PathBuf>,
    ending: AtomicBool,
}

impl ReadyFile {
    pub fn new(path: Option<PathBuf>) -> Self {
        Self {
            path,
            ending: AtomicBool::new(false),
        }
    }

    /// Removes the file of a previous run: it says nothing of this one.
    pub fn clear(&self) {
        if let Some(path) = &self.path
            && let Err(e) = fs::remove_file(path)
            && e.kind() != ErrorKind::NotFound
        {
            warn(path, &e);
        }
    }

    /// Creates the file on a thread of its own: the caller shares its thread with the alarm, and
    /// the path may be on a disk that hangs.
    pub fn create(self: &Arc<Self>) {
        let Some(path) = &self.path else {
            return;
        };
        let ready = self.clone();
        let spawned = std::thread::Builder::new()
            .name("melosik-ready".into())
            .spawn(move || ready.create_with(|path| File::create(path).map(drop)));
        if let Err(e) = spawned {
            warn(path, &e);
        }
    }

    /// The end may come at any point of the creation: it is looked at again once the file is
    /// there, because [`ReadyFile::end`] may have passed before.
    fn create_with(&self, create: impl FnOnce(&Path) -> io::Result<()>) {
        let Some(path) = &self.path else {
            return;
        };
        if self.ending.load(SeqCst) {
            return;
        }
        if let Err(e) = create(path) {
            warn(path, &e);
        }
        if self.ending.load(SeqCst) {
            let _ = fs::remove_file(path);
        }
    }

    /// Removes the file for good. Called while other threads are stuck: no lock, and no log, not
    /// even of a failure.
    pub fn end(&self) {
        self.ending.store(true, SeqCst);
        if let Some(path) = &self.path {
            let _ = fs::remove_file(path);
        }
    }
}

fn warn(path: &Path, error: &io::Error) {
    tracing::warn!(
        path = %path.display(),
        %error,
        "--ready-file: cannot be written; the app goes on without it"
    );
}

/// With a path, removes the file then calls `stop` on SIGTERM or SIGINT. On a thread and a
/// runtime of its own: these signals no longer kill the process by themselves, and a stuck io
/// thread must not make it ignore them.
pub fn on_stop_signal(ready: &Arc<ReadyFile>, stop: impl FnOnce() + Send + 'static) {
    let Some(path) = &ready.path else {
        return;
    };
    let on_signal = ready.clone();
    let listening = tokio::runtime::Builder::new_current_thread()
        .enable_io()
        .build()
        .and_then(|rt| {
            let (mut term, mut int) = {
                let _in = rt.enter();
                (
                    signal(SignalKind::terminate())?,
                    signal(SignalKind::interrupt())?,
                )
            };
            std::thread::Builder::new()
                .name("melosik-stop".into())
                .spawn(move || {
                    rt.block_on(async {
                        tokio::select! {
                            _ = term.recv() => {}
                            _ = int.recv() => {}
                        }
                    });
                    on_signal.end();
                    stop();
                })
        });
    if let Err(e) = listening {
        tracing::warn!(
            path = %path.display(),
            error = %e,
            "--ready-file: no signal handler; the file is not removed on SIGTERM or SIGINT"
        );
    }
}

#[cfg(test)]
mod tests {
    use std::process::Command;
    use std::time::{Duration, Instant};

    use super::*;
    use crate::tests::logged;

    fn at(path: &Path) -> Arc<ReadyFile> {
        Arc::new(ReadyFile::new(Some(path.to_owned())))
    }

    fn touch(path: &Path) -> io::Result<()> {
        File::create(path).map(drop)
    }

    fn appears(path: &Path) -> bool {
        let deadline = Instant::now() + Duration::from_secs(30);
        while !path.exists() && Instant::now() < deadline {
            std::thread::park_timeout(Duration::from_millis(5));
        }
        path.exists()
    }

    #[test]
    fn the_file_is_there_from_the_creation_to_the_end() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ready");
        let ready = at(&path);
        ready.create();
        assert!(appears(&path));
        ready.end();
        assert!(!path.exists());
    }

    #[test]
    fn the_file_of_a_previous_run_is_cleared_without_a_word() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ready");
        touch(&path).unwrap();
        let ((), log) = logged(|| {
            at(&path).clear();
            assert!(!path.exists());
            at(&path).clear();
        });
        assert!(log.is_empty(), "{log}");
    }

    #[test]
    fn nothing_is_created_once_the_end_has_begun() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ready");
        let ready = at(&path);
        ready.end();
        ready.create_with(|_| panic!("created after the end"));
        assert!(!path.exists());
    }

    #[test]
    fn an_end_during_the_creation_leaves_no_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ready");
        let ready = at(&path);
        ready.create_with(|path| {
            ready.end();
            touch(path)
        });
        assert!(!path.exists());
    }

    #[test]
    fn a_file_that_cannot_be_written_is_a_warning_naming_the_option_and_the_path() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("missing/ready");
        let ((), log) = logged(|| at(&path).create_with(touch));
        assert!(
            log.contains("WARN") && log.contains("--ready-file"),
            "{log}"
        );
        assert!(log.contains(path.to_str().unwrap()), "{log}");
        // A directory cannot be removed as a file.
        let ((), log) = logged(|| at(dir.path()).clear());
        assert!(
            log.contains("WARN") && log.contains("--ready-file"),
            "{log}"
        );
    }

    #[test]
    fn a_disk_that_hangs_does_not_hold_the_caller() {
        let dir = tempfile::tempdir().unwrap();
        // Opening a fifo for writing blocks as long as nobody reads it.
        let path = dir.path().join("ready");
        assert!(
            Command::new("mkfifo")
                .arg(&path)
                .status()
                .unwrap()
                .success()
        );
        let ready = at(&path);
        ready.create();
        ready.end();
    }

    #[test]
    fn without_a_path_nothing_happens() {
        let ready = Arc::new(ReadyFile::new(None));
        let ((), log) = logged(|| {
            ready.clear();
            ready.create();
            ready.create_with(|_| panic!("no path to create"));
            on_stop_signal(&ready, || panic!("no signal is listened to"));
            ready.end();
        });
        assert!(log.is_empty(), "{log}");
    }
}
