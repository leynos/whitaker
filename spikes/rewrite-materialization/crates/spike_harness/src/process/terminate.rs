//! Process-tree setup and termination for a bounded child run.
//!
//! A stored compiler or wrapper can outlive the direct child when a deadline
//! kills only that child. On Unix each bounded command leads its own process
//! group, and termination signals the group before killing and reaping the
//! direct child. Windows builds keep the direct-child behaviour because the
//! harness does not run there.

#[cfg(unix)]
use std::os::unix::process::CommandExt as _;
use std::process::{Child, Command, Stdio};

/// Place `command` at the head of its own process group on Unix.
#[cfg(unix)]
pub(super) fn configure_process_group(command: &mut Command) { command.process_group(0); }

/// Leave `command` in the parent's process group off Unix.
#[cfg(not(unix))]
pub(super) fn configure_process_group(_command: &mut Command) {}

/// Kill the child's process group, then the child, and reap it.
pub(super) fn terminate(child: &mut Child) {
    kill_group(child.id());
    drop(child.kill());
    drop(child.wait());
}

/// Signal the process group led by `pid`, when Unix process groups exist.
///
/// `std` exposes no portable signal call, and the spike's dependency list has
/// no `libc`; `/bin/kill` is present on the Unix hosts the harness runs on,
/// with `kill` on `PATH` as the fallback. A failed signal is ignored because
/// the direct child is still killed and reaped afterwards.
#[cfg(unix)]
pub(super) fn kill_group(pid: u32) {
    let group = format!("-{pid}");
    for program in ["/bin/kill", "kill"] {
        let status = Command::new(program)
            .args(["-s", "KILL", "--", group.as_str()])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        if status.is_ok() {
            break;
        }
    }
}

/// Do nothing off Unix; `terminate` still kills the direct child.
#[cfg(not(unix))]
pub(super) fn kill_group(_pid: u32) {}
