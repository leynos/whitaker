//! Process-tree setup and termination for a bounded child run.
//!
//! A stored compiler or wrapper can outlive the direct child when a deadline
//! kills only that child. On Unix each bounded command leads its own process
//! group, and termination signals the group before killing and reaping the
//! direct child. Windows builds keep the direct-child behaviour because the
//! harness does not run there.

#[cfg(unix)]
use std::os::unix::process::CommandExt as _;
#[cfg(unix)]
use std::path::Path;
#[cfg(unix)]
use std::process::Stdio;
use std::process::{Child, Command};
#[cfg(unix)]
use std::time::{Duration, Instant};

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
    signal_group_with(pid, programs, timeout, run_kill)
}

/// Signal `pid`'s group with an injectable signal-program runner.
///
/// `run_kill` takes the program, the negative group id, and the per-program
/// timeout. Tests inject a stalled program whose helper-group cleanup fails
/// followed by a real successful fallback, proving the cleanup failure is
/// reported even when the original group is signalled.
#[cfg(unix)]
fn signal_group_with<F>(
    pid: u32,
    programs: &[&Path],
    timeout: Duration,
    run_kill: F,
) -> Option<String>
where
    F: Fn(&Path, &str, Duration) -> Result<(), String>,
{
    let group = format!("-{pid}");
    let mut failures = Vec::new();
    let mut helper_cleanup_failures = Vec::new();
    for program in programs {
        match run_kill(program, &group, timeout) {
            Ok(()) if helper_cleanup_failures.is_empty() => return None,
            Ok(()) => {
                return Some(format!(
                    "could not clean up a stalled signal helper: {}",
                    helper_cleanup_failures.join("; ")
                ));
            }
            Err(failure) => {
                helper_cleanup_failures.extend(cleanup_failure_of(&failure));
                failures.push(failure);
            }
        }
    }
    let group_failure = format!(
        "could not signal process group {group}: {}",
        failures.join("; ")
    );
    if helper_cleanup_failures.is_empty() {
        Some(group_failure)
    } else {
        Some(format!(
            "{group_failure}; could not clean up a stalled signal helper: {}",
            helper_cleanup_failures.join("; ")
        ))
    }
}

/// Return the helper-group cleanup detail when `failure` carries one.
///
/// The detail is recorded independently of whether the original group is
/// later signalled by a fallback program, so a surviving helper descendant is
/// never hidden by a successful fallback.
#[cfg(unix)]
fn cleanup_failure_of(failure: &str) -> Option<String> {
    let (_, detail) = failure.split_once("cleanup failed: ")?;
    Some(String::from(detail))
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
            let cleanup = kill_signal_program(&mut child);
            Err(stalled_failure(program, &wait_failure, cleanup))
        }
    }
}

/// Render the failure for a stalled signal program and its cleanup.
#[cfg(unix)]
fn stalled_failure(program: &Path, wait_failure: &str, cleanup: Result<(), String>) -> String {
    match cleanup {
        Ok(()) => format!("`{}` {wait_failure}", program.display()),
        Err(cleanup_failure) => format!(
            "`{}` {wait_failure}; cleanup failed: {cleanup_failure}",
            program.display()
        ),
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
/// `child.wait()` then reap it. A failure to signal the helper's group is
/// returned so the caller can report that descendants may have survived.
#[cfg(unix)]
fn kill_signal_program(child: &mut Child) -> Result<(), String> {
    kill_signal_program_with(child, raw_kill_group)
}

/// Kill a stalled signal program with an injectable raw-group signaller.
///
/// Tests inject a failing signaller to prove the failure is reported rather
/// than discarded, while the direct helper process is still killed and reaped.
#[cfg(unix)]
fn kill_signal_program_with<F>(child: &mut Child, raw_kill: F) -> Result<(), String>
where
    F: FnOnce(u32) -> Result<(), String>,
{
    let group_result = raw_kill(child.id());
    drop(child.kill());
    drop(child.wait());
    group_result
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
mod tests;
