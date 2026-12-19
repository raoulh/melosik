//! Confirms the running system once the app is alive: runs `system.healthy_command`.

use std::process::Stdio;
use std::time::Duration;

use tokio::process::Command;
use tokio::time::{Instant, sleep_until, timeout};

/// How long after the start the app has to become alive.
pub const WINDOW: Duration = Duration::from_secs(30);

/// How often the criteria are looked at while waiting; they are flags, not events.
pub const POLL: Duration = Duration::from_secs(1);

/// A hung command must not keep a task around forever.
pub const RUN_LIMIT: Duration = Duration::from_secs(30);

#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Ran,
    NoCommand,
    NotAlive,
}

/// Waits up to `window` for `missing` to name no criterion, then runs `command` once. The
/// io runtime answering is shown by this task running at all. A command that fails is
/// logged: the app goes on, and the next start runs it again.
pub async fn confirm(
    command: Option<&[String]>,
    missing: impl Fn() -> Vec<&'static str>,
    window: Duration,
    poll: Duration,
    run_limit: Duration,
) -> Outcome {
    let Some((program, args)) = command.and_then(<[String]>::split_first) else {
        return Outcome::NoCommand;
    };
    let deadline = Instant::now() + window;
    loop {
        let lacking = missing();
        if lacking.is_empty() {
            break;
        }
        if Instant::now() >= deadline {
            tracing::warn!(
                missing = lacking.join(", "),
                "not alive after {window:?}; the system is not confirmed"
            );
            return Outcome::NotAlive;
        }
        sleep_until((Instant::now() + poll).min(deadline)).await;
    }
    run(program, args, run_limit).await;
    Outcome::Ran
}

async fn run(program: &str, args: &[String], limit: Duration) {
    let shown = format!("{program} {}", args.join(" "));
    let child = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .kill_on_drop(true)
        .status();
    match timeout(limit, child).await {
        Ok(Ok(status)) if status.success() => {
            tracing::info!(command = shown, "the system is confirmed");
        }
        Ok(Ok(status)) => tracing::warn!(command = shown, %status, "healthy_command failed"),
        Ok(Err(e)) => tracing::warn!(command = shown, error = %e, "healthy_command did not start"),
        Err(_) => tracing::warn!(
            command = shown,
            "healthy_command did not end within {limit:?}"
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::logged;
    use std::path::Path;

    const MS: Duration = Duration::from_millis(10);

    fn go(
        command: Option<Vec<String>>,
        missing: impl Fn() -> Vec<&'static str>,
        window: Duration,
        limit: Duration,
    ) -> (Outcome, String) {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        logged(|| rt.block_on(confirm(command.as_deref(), missing, window, MS, limit)))
    }

    fn touch(path: &Path) -> Option<Vec<String>> {
        Some(vec!["touch".into(), path.display().to_string()])
    }

    #[test]
    fn runs_once_when_alive() {
        let dir = tempfile::tempdir().unwrap();
        let mark = dir.path().join("good");
        let (out, log) = go(touch(&mark), Vec::new, Duration::from_secs(5), RUN_LIMIT);
        assert_eq!(out, Outcome::Ran);
        assert!(mark.exists());
        assert!(log.contains("confirmed"), "{log}");
    }

    #[test]
    fn waits_for_the_last_criterion() {
        let dir = tempfile::tempdir().unwrap();
        let mark = dir.path().join("good");
        let calls = std::cell::Cell::new(0);
        let missing = || {
            calls.set(calls.get() + 1);
            if calls.get() < 3 {
                vec!["first frame"]
            } else {
                vec![]
            }
        };
        let (out, _) = go(touch(&mark), missing, Duration::from_secs(5), RUN_LIMIT);
        assert_eq!(out, Outcome::Ran);
        assert_eq!(calls.get(), 3);
        assert!(mark.exists());
    }

    #[test]
    fn runs_nothing_and_names_what_is_missing() {
        let dir = tempfile::tempdir().unwrap();
        let mark = dir.path().join("good");
        let missing = || vec!["audio output (audio.output)", "first frame"];
        let (out, log) = go(touch(&mark), missing, 5 * MS, RUN_LIMIT);
        assert_eq!(out, Outcome::NotAlive);
        assert!(!mark.exists());
        assert!(log.contains("WARN"), "{log}");
        assert!(
            log.contains("audio output (audio.output), first frame"),
            "{log}"
        );
    }

    #[test]
    fn without_a_command_nothing_runs() {
        let missing = || vec!["first frame"];
        assert_eq!(go(None, missing, MS, RUN_LIMIT).0, Outcome::NoCommand);
        assert_eq!(
            go(Some(vec![]), Vec::new, MS, RUN_LIMIT).0,
            Outcome::NoCommand
        );
    }

    #[test]
    fn arguments_are_not_given_to_a_shell() {
        let dir = tempfile::tempdir().unwrap();
        let mark = dir.path().join("a b; c");
        let (out, _) = go(touch(&mark), Vec::new, Duration::from_secs(5), RUN_LIMIT);
        assert_eq!(out, Outcome::Ran);
        assert!(mark.exists());
    }

    #[test]
    fn a_failing_command_is_logged_not_fatal() {
        let (out, log) = go(
            Some(vec!["false".into()]),
            Vec::new,
            Duration::from_secs(5),
            RUN_LIMIT,
        );
        assert_eq!(out, Outcome::Ran);
        assert!(
            log.contains("WARN") && log.contains("healthy_command failed"),
            "{log}"
        );
        assert!(log.contains("false"), "{log}");
    }

    #[test]
    fn a_missing_program_is_logged() {
        let cmd = Some(vec!["/nonexistent/melosik-mark-good".into()]);
        let (out, log) = go(cmd, Vec::new, Duration::from_secs(5), RUN_LIMIT);
        assert_eq!(out, Outcome::Ran);
        assert!(log.contains("did not start"), "{log}");
    }

    #[test]
    fn a_hung_command_is_cut() {
        let cmd = Some(vec!["sleep".into(), "30".into()]);
        let (out, log) = go(cmd, Vec::new, Duration::from_secs(5), 5 * MS);
        assert_eq!(out, Outcome::Ran);
        assert!(log.contains("did not end"), "{log}");
    }
}
