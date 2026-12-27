//! Runs a command of the config: no shell, a bounded time and a bounded output.

use std::process::Stdio;
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::process::Command;
use tokio::task::JoinHandle;
use tokio::time::{Instant, timeout, timeout_at};

use melosik_linux::system::RealtimeCpu;

/// What is kept of each stream of the command.
pub const OUTPUT_LIMIT: u64 = 2048;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failure {
    /// `false` when the program could not start: it will not start at the next attempt either.
    pub started: bool,
    pub why: String,
}

impl Failure {
    fn new(started: bool, why: String) -> Self {
        Self { started, why }
    }
}

/// A command that ended with success. Its output is only waited for by [`Success::stdout`]: a
/// background process it left may hold the pipe open.
#[derive(Debug)]
pub struct Success {
    readers: Readers,
    deadline: Instant,
}

impl Success {
    /// What the command printed, trimmed.
    pub async fn stdout(mut self) -> Result<String, Failure> {
        let failed = |why: &str| Err(Failure::new(true, why.into()));
        match timeout_at(self.deadline, &mut self.readers.out).await {
            Ok(Ok(kept)) if !kept.cut => Ok(kept.text),
            Ok(Ok(_)) => failed("printed too much"),
            Ok(Err(_)) | Err(_) => failed("did not close its output"),
        }
    }
}

#[derive(Debug)]
struct Readers {
    out: JoinHandle<Kept>,
    err: JoinHandle<Kept>,
}

impl Drop for Readers {
    fn drop(&mut self) {
        self.out.abort();
        self.err.abort();
    }
}

#[derive(Debug, Default)]
struct Kept {
    text: String,
    cut: bool,
}

/// Runs `program` until it ends, at most for `limit`, then kills it. `realtime_cpu` is the limit
/// the child gets instead of the one of this process.
pub async fn run<S: AsRef<std::ffi::OsStr>>(
    program: &str,
    args: &[S],
    limit: Duration,
    realtime_cpu: RealtimeCpu,
) -> Result<Success, Failure> {
    // Piped, never inherited: an orphaned child must not hold the supervisor's log pipe open.
    let mut command = Command::new(program);
    realtime_cpu.give_to(command.as_std_mut());
    let mut child = command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| Failure::new(false, format!("did not start: {e}")))?;
    let (Some(out), Some(err)) = (child.stdout.take(), child.stderr.take()) else {
        return Err(Failure::new(false, "has no output pipes".into()));
    };
    let deadline = Instant::now() + limit;
    let mut readers = Readers {
        out: tokio::spawn(capture(out)),
        err: tokio::spawn(capture(err)),
    };
    let Ok(status) = timeout(limit, child.wait()).await else {
        // Killed and reaped here: a grandchild holding the pipes must not outlast the bound.
        let _ = child.kill().await;
        return Err(Failure::new(true, format!("did not end within {limit:?}")));
    };
    match status {
        Ok(status) if status.success() => Ok(Success { readers, deadline }),
        Ok(status) => {
            // A background process may keep the pipes open: the read ends at the deadline.
            let both = async { tokio::join!(&mut readers.out, &mut readers.err) };
            let (out, err) = match timeout_at(deadline, both).await {
                Ok((out, err)) => (out.unwrap_or_default(), err.unwrap_or_default()),
                Err(_) => Default::default(),
            };
            let output = output(&out.text, &err.text);
            Err(Failure::new(true, format!("failed: {status}{output}")))
        }
        Err(e) => Err(Failure::new(true, format!("could not be waited for: {e}"))),
    }
}

/// Reads at most [`OUTPUT_LIMIT`] bytes and drains the rest, so that the child never blocks
/// on a full pipe.
async fn capture(mut pipe: impl AsyncRead + Unpin) -> Kept {
    let mut kept = Vec::new();
    let _ = (&mut pipe).take(OUTPUT_LIMIT).read_to_end(&mut kept).await;
    let rest = tokio::io::copy(&mut pipe, &mut tokio::io::sink()).await;
    Kept {
        text: String::from_utf8_lossy(&kept).trim().to_owned(),
        cut: rest.is_ok_and(|n| n > 0),
    }
}

fn output(out: &str, err: &str) -> String {
    let mut text = String::new();
    if !out.is_empty() {
        text += &format!("; stdout: {out}");
    }
    if !err.is_empty() {
        text += &format!("; stderr: {err}");
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    const LONG: Duration = Duration::from_secs(20);

    async fn sh(script: &str, limit: Duration) -> Result<String, Failure> {
        let args = ["-c", script];
        run("sh", &args, limit, RealtimeCpu::current())
            .await?
            .stdout()
            .await
    }

    #[tokio::test]
    async fn the_output_of_a_success_is_returned() {
        assert_eq!(sh("echo a; echo b", LONG).await.unwrap(), "a\nb");
    }

    #[tokio::test]
    async fn an_output_past_the_bound_is_a_failure() {
        let print = |n: u64| format!("head -c {n} /dev/zero | tr '\\0' x");
        let kept = sh(&print(OUTPUT_LIMIT), LONG).await.unwrap();
        assert_eq!(kept.len() as u64, OUTPUT_LIMIT);
        let failed = sh(&print(OUTPUT_LIMIT + 1), LONG).await.unwrap_err();
        assert_eq!(failed, Failure::new(true, "printed too much".into()));
    }

    #[tokio::test]
    async fn an_output_held_open_ends_at_the_limit() {
        let failed = sh("tail -f /dev/null & exit 0", Duration::from_millis(300)).await;
        assert_eq!(
            failed.unwrap_err(),
            Failure::new(true, "did not close its output".into())
        );
    }

    #[tokio::test]
    async fn a_failure_carries_the_status_and_both_streams() {
        let failed = sh("echo a; echo b >&2; exit 3", LONG).await.unwrap_err();
        assert!(failed.started);
        assert_eq!(failed.why, "failed: exit status: 3; stdout: a; stderr: b",);
    }

    #[tokio::test]
    async fn an_absent_program_did_not_start() {
        let none: [&str; 0] = [];
        let failed = run("/nowhere/clock", &none, LONG, RealtimeCpu::current()).await;
        let failed = failed.unwrap_err();
        assert!(!failed.started && failed.why.starts_with("did not start"));
    }
}
