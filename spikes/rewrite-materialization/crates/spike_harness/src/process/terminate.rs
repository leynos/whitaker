//! Process-tree setup and termination for a bounded child run.
//!
//! A stored compiler or wrapper can outlive the direct child when a deadline
//! kills only that child. On Unix each bounded command leads its own process
//! group, and termination signals the group before killing and reaping the
//! direct child. Windows builds keep the direct-child behaviour because the
//! harness does not run there.

#[cfg(unix)]
use std::os::unix::process::CommandExt as _;
use std::{
    path::Path,
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

/// How long one signal program may run before it is killed and the fallback
/// tried.
///
/// Signalling runs during cleanup, after a failure has already been recorded.
/// A stalled or hijacked `kill` on `PATH` must not turn that cleanup into an
/// unbounded wait, so each attempt is bounded and its own process group is
/// reaped before the next program is tried.
#[cfg(unix)]
pub(super) const SIGNAL_TIMEOUT: Duration = Duration::from_secs(5);

/// How often a signalling attempt checks whether the program has exited.
#[cfg(unix)]
const SIGNAL_POLL_INTERVAL: Duration = Duration::from_millis(5);

/// Place `command` at the head of its own process group on Unix.
#[cfg(unix)]
pub(super) fn configure_process_group(command: &mut Command) { command.process_group(0); }

/// Leave `command` in the parent's process group off Unix.
#[cfg(not(unix))]
pub(super) fn configure_process_group(_command: &mut Command) {}

/// Kill the child's process group, then the child, and reap it.
///
/// Returns a cleanup diagnostic when no signal program could signal the group;
/// the direct child is still killed and reaped.
pub(super) fn terminate(child: &mut Child) -> Option<String> {
    let failure = kill_group(child.id());
    finish_terminate(child, failure)
}

/// Kill and reap the direct child after a signalling attempt.
fn finish_terminate(child: &mut Child, failure: Option<String>) -> Option<String> {
    drop(child.kill());
    drop(child.wait());
    failure
}

/// Terminate `child` with explicit signal programs and timeout.
///
/// Tests use this seam to control both signal attempts without depending on
/// the host's `/bin/kill` or `PATH`, proving the direct child is still killed
/// and reaped when signalling fails or stalls.
#[cfg(all(test, unix))]
pub(super) fn terminate_with_timeout(
    child: &mut Child,
    programs: &[&Path],
    timeout: Duration,
) -> Option<String> {
    let failure = signal_group_with_timeout(child.id(), programs, timeout);
    finish_terminate(child, failure)
}

/// Signal the process group led by `pid`, when Unix process groups exist.
///
/// Tries `/bin/kill` and then `kill` from `PATH`, checking each exit status so
/// a program that starts but fails does not suppress the fallback. Returns a
/// diagnostic naming every failed attempt when neither signalled the group.
#[cfg(unix)]
pub(super) fn kill_group(pid: u32) -> Option<String> {
    signal_group(pid, &[Path::new("/bin/kill"), Path::new("kill")])
}

/// Signal `pid`'s group by trying each `programs` entry until one succeeds.
#[cfg(unix)]
fn signal_group(pid: u32, programs: &[&Path]) -> Option<String> {
    signal_group_with_timeout(pid, programs, SIGNAL_TIMEOUT)
}

/// Signal `pid`'s group with an explicit per-program timeout.
///
/// Tests supply the timeout directly so a stalled signal program is proven
/// bounded without waiting for the production budget.
#[cfg(unix)]
fn signal_group_with_timeout(pid: u32, programs: &[&Path], timeout: Duration) -> Option<String> {
    let group = format!("-{pid}");
    let mut failures = Vec::new();
    for program in programs {
        match run_kill(program, &group, timeout) {
            Ok(()) => return None,
            Err(failure) => failures.push(failure),
        }
    }
    Some(format!(
        "could not signal process group {group}: {}",
        failures.join("; ")
    ))
}

/// Run one signal program against a negative process-group id, bounded by
/// `timeout`.
#[cfg(unix)]
fn run_kill(program: &Path, group: &str, timeout: Duration) -> Result<(), String> {
    let mut command = Command::new(program);
    command
        .args(["-s", "KILL", "--", group])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    configure_process_group(&mut command);
    let mut child = command
        .spawn()
        .map_err(|error| format!("`{}` could not be started: {error}", program.display()))?;
    match wait_bounded(&mut child, Instant::now(), timeout) {
        Ok(exit_status) if exit_status.success() => Ok(()),
        Ok(exit_status) => Err(format!("`{}` exited with {exit_status}", program.display())),
        Err(wait_failure) => {
            kill_signal_program(&mut child);
            Err(format!("`{}` {wait_failure}", program.display()))
        }
    }
}

/// Wait for a signal program to exit within `timeout`.
#[cfg(unix)]
fn wait_bounded(
    child: &mut Child,
    started: Instant,
    timeout: Duration,
) -> Result<std::process::ExitStatus, String> {
    loop {
        match child.try_wait() {
            Ok(Some(exit_status)) => return Ok(exit_status),
            Ok(None) if started.elapsed() >= timeout => {
                return Err(format!("did not exit within {timeout:?}"));
            }
            Ok(None) => {}
            Err(error) => return Err(format!("could not be waited on: {error}")),
        }
        std::thread::sleep(SIGNAL_POLL_INTERVAL);
    }
}

/// Kill a stalled signal program without starting another signal program.
///
/// Calling `terminate` here would run `kill_group` again; if the fallback
/// `kill` is the program that stalled, that cleanup would recurse. The
/// signal program was placed at the head of its own process group, so one
/// raw `/bin/kill -s KILL -- -<pid>` is enough; `child.kill()` and
/// `child.wait()` then reap it.
#[cfg(unix)]
fn kill_signal_program(child: &mut Child) {
    drop(raw_kill_group(child.id()));
    drop(child.kill());
    drop(child.wait());
}

/// Send `SIGKILL` to the process group led by `pid` with `/bin/kill` only.
///
/// `run_kill` bounds the wait for that program, but the program itself is
/// not waited on without a bound, so a malicious `/bin/kill` cannot stall
/// this path either.
#[cfg(unix)]
fn raw_kill_group(pid: u32) -> Result<(), String> {
    let group = format!("-{pid}");
    let mut command = Command::new("/bin/kill");
    command
        .args(["-s", "KILL", "--", &group])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    configure_process_group(&mut command);
    let mut child = command
        .spawn()
        .map_err(|error| format!("`/bin/kill` could not be started: {error}"))?;
    match wait_bounded(&mut child, Instant::now(), SIGNAL_TIMEOUT) {
        Ok(exit_status) if exit_status.success() => Ok(()),
        Ok(exit_status) => Err(format!("`/bin/kill` exited with {exit_status}")),
        Err(wait_failure) => {
            drop(child.kill());
            drop(child.wait());
            Err(format!("`/bin/kill` {wait_failure}"))
        }
    }
}

/// Do nothing off Unix; `terminate` still kills the direct child.
#[cfg(not(unix))]
pub(super) fn kill_group(_pid: u32) -> Option<String> { None }

#[cfg(all(test, unix))]
mod tests {
    use std::{os::unix::fs::PermissionsExt as _, path::PathBuf};

    use super::*;

    /// Write an executable shell script and return its path.
    fn script(directory: &Path, name: &str, body: &str) -> std::io::Result<PathBuf> {
        let path = directory.join(name);
        std::fs::write(&path, body)?;
        let mut permissions = std::fs::metadata(&path)?.permissions();
        permissions.set_mode(0o755);
        std::fs::set_permissions(&path, permissions)?;
        Ok(path)
    }

    #[test]
    fn a_failing_signal_program_falls_back_to_the_next() {
        let directory = tempfile::tempdir().expect("a temporary directory must be creatable");
        let marker = directory.path().join("called");
        let failing = script(directory.path(), "kill-fails", "#!/bin/sh\nexit 1\n")
            .expect("the failing script must be written");
        let succeeding = script(
            directory.path(),
            "kill-succeeds",
            &format!("#!/bin/sh\nprintf called > '{}'\n", marker.display()),
        )
        .expect("the succeeding script must be written");
        let warning = signal_group(4242, &[failing.as_path(), succeeding.as_path()]);
        assert!(
            warning.is_none(),
            "a fallback success must clear the cleanup warning, got {warning:?}"
        );
        assert_eq!(
            std::fs::read_to_string(&marker).expect("the fallback must write its marker"),
            "called",
            "the second signal program must have run after the first failed"
        );
    }

    #[test]
    fn a_stalled_signal_program_is_bounded_and_killed() {
        let directory = tempfile::tempdir().expect("a temporary directory must be creatable");
        let pid_file = directory.path().join("stalled.pid");
        let stalled = script(
            directory.path(),
            "kill-stalls",
            &format!(
                "#!/bin/sh\necho $$ > '{}'\nexec sleep 30\n",
                pid_file.display()
            ),
        )
        .expect("the stalled script must be written");
        let started = Instant::now();
        let warning =
            signal_group_with_timeout(4242, &[stalled.as_path()], Duration::from_millis(100))
                .expect("a stalled signal program must produce a diagnostic");
        let elapsed = started.elapsed();
        assert!(
            elapsed < Duration::from_secs(2),
            "the stalled signal attempt must be bounded, took {elapsed:?}"
        );
        assert!(
            warning.contains("did not exit within"),
            "the diagnostic must report the timeout, got `{warning}`"
        );
        let pid = std::fs::read_to_string(&pid_file)
            .expect("the stalled program must have recorded its pid")
            .trim()
            .to_owned();
        let proc_path = format!("/proc/{pid}");
        let mut gone = false;
        for _ in 0..200 {
            if !std::path::Path::new(&proc_path).exists() {
                gone = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(
            gone,
            "the stalled signal program {pid} must be killed and reaped"
        );
    }

    #[test]
    fn a_stalled_fallback_signal_program_is_bounded_without_recursion() {
        let directory = tempfile::tempdir().expect("a temporary directory must be creatable");
        let pid_file = directory.path().join("stalled-fallback.pid");
        let failing = script(directory.path(), "kill-fails", "#!/bin/sh\nexit 1\n")
            .expect("the failing script must be written");
        let stalled = script(
            directory.path(),
            "kill-stalls",
            &format!(
                "#!/bin/sh\necho $$ > '{}'\nexec sleep 30\n",
                pid_file.display()
            ),
        )
        .expect("the stalled script must be written");
        let started = Instant::now();
        let warning = signal_group_with_timeout(
            4243,
            &[failing.as_path(), stalled.as_path()],
            Duration::from_millis(100),
        )
        .expect("both failed signal attempts must produce a diagnostic");
        let elapsed = started.elapsed();
        assert!(
            elapsed < Duration::from_secs(2),
            "a stalled fallback must be bounded without recursion, took {elapsed:?}"
        );
        assert!(
            warning.contains("exited with") && warning.contains("did not exit within"),
            "the diagnostic must report both attempts, got `{warning}`"
        );
        let pid = std::fs::read_to_string(&pid_file)
            .expect("the stalled script must have recorded its pid")
            .trim()
            .to_owned();
        assert!(
            !std::path::Path::new(&format!("/proc/{pid}")).exists(),
            "the stalled fallback {pid} must be killed and reaped"
        );
    }

    #[test]
    fn an_unsuccessful_signal_is_reported() {
        let directory = tempfile::tempdir().expect("a temporary directory must be creatable");
        let failing = script(directory.path(), "kill-fails", "#!/bin/sh\nexit 1\n")
            .expect("the failing script must be written");
        let missing = directory.path().join("missing-kill");
        let warning = signal_group(4242, &[failing.as_path(), missing.as_path()])
            .expect("both failed signal attempts must produce a diagnostic");
        assert!(
            warning.contains("-4242")
                && warning.contains("exited with")
                && warning.contains("could not be started"),
            "the diagnostic must name the group and both failures, got `{warning}`"
        );
    }
}
