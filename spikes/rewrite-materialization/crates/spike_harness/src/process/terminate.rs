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
};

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
    drop(child.kill());
    drop(child.wait());
    failure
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
    let group = format!("-{pid}");
    let mut failures = Vec::new();
    for program in programs {
        match run_kill(program, &group) {
            Ok(()) => return None,
            Err(failure) => failures.push(failure),
        }
    }
    Some(format!(
        "could not signal process group {group}: {}",
        failures.join("; ")
    ))
}

/// Run one signal program against a negative process-group id.
#[cfg(unix)]
fn run_kill(program: &Path, group: &str) -> Result<(), String> {
    let outcome = Command::new(program)
        .args(["-s", "KILL", "--", group])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    match outcome {
        Ok(exit_status) if exit_status.success() => Ok(()),
        Ok(exit_status) => Err(format!("`{}` exited with {exit_status}", program.display())),
        Err(error) => Err(format!(
            "`{}` could not be started: {error}",
            program.display()
        )),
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
