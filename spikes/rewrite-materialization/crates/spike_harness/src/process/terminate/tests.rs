//! Unit tests for process-group signalling and termination.
//!
//! These cover fallback, unsuccessful signalling, and bounded non-recursive
//! cleanup of stalled signal programs.

#![expect(
    clippy::expect_used,
    reason = "test helpers construct temporary fixtures and literal commands"
)]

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
    let warning = signal_group_with_timeout(4242, &[stalled.as_path()], Duration::from_millis(100))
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
fn a_helper_cleanup_failure_is_kept_when_the_fallback_succeeds() {
    let directory = tempfile::tempdir().expect("a temporary directory must be creatable");
    let stalled_path = directory.path().join("stalled-kill");
    let fallback = script(directory.path(), "kill-succeeds", "#!/bin/sh\nexit 0\n")
        .expect("the succeeding script must be written");
    let stalled_message = format!(
        "`{}` did not exit within 100ms; cleanup failed: synthetic helper descendant survived",
        stalled_path.display()
    );
    let outcome = signal_group_with(
        4244,
        &[stalled_path.as_path(), fallback.as_path()],
        Duration::from_millis(100),
        |program, _, _| {
            if program == stalled_path.as_path() {
                Err(stalled_message.clone())
            } else {
                run_kill(program, "-4244", Duration::from_millis(100))
            }
        },
    );
    let warning = outcome.expect("the helper cleanup failure must be reported");
    assert!(
        warning.contains("could not clean up a stalled signal helper")
            && warning.contains("synthetic helper descendant survived"),
        "a successful fallback must not hide the helper cleanup failure, got `{warning}`"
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

/// Spawn a helper that forks a sleeping descendant and records both pids.
fn spawn_helper_with_descendant(descendant_pid_file: &Path, helper_pid_file: &Path) -> Child {
    let mut command = Command::new("/bin/sh");
    command
        .args([
            "-c",
            &format!(
                "sleep 30 & echo $! > '{}'; echo $$ > '{}'; wait",
                descendant_pid_file.display(),
                helper_pid_file.display()
            ),
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    configure_process_group(&mut command);
    let mut child = command.spawn().expect("the helper must spawn");
    for _ in 0..400 {
        if helper_pid_file.exists() && descendant_pid_file.exists() {
            return child;
        }
        if child
            .try_wait()
            .expect("the helper must be waitable")
            .is_some()
        {
            break;
        }
        std::thread::sleep(SIGNAL_POLL_INTERVAL);
    }
    drop(kill_signal_program(&mut child));
    panic!("the helper must record its pid and its descendant's pid");
}

/// Read a pid file written by a test helper.
fn recorded_pid(path: &Path) -> String {
    std::fs::read_to_string(path)
        .expect("the helper must record its pid")
        .trim()
        .to_owned()
}

#[test]
fn a_stalled_helper_with_a_descendant_reports_failed_group_cleanup() {
    let directory = tempfile::tempdir().expect("a temporary directory must be creatable");
    let helper_pid_file = directory.path().join("helper.pid");
    let descendant_pid_file = directory.path().join("descendant.pid");
    let mut child = spawn_helper_with_descendant(&descendant_pid_file, &helper_pid_file);
    let started = Instant::now();
    let outcome = kill_signal_program_with(&mut child, |_| {
        Err(String::from("synthetic raw group failure"))
    });
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "the cleanup must be bounded"
    );
    let failure = outcome.expect_err("the failed group signal must be reported");
    assert!(
        failure.contains("synthetic raw group failure"),
        "the failure must name the group-cleanup fault, got `{failure}`"
    );
    let helper_pid = recorded_pid(&helper_pid_file);
    assert!(
        !std::path::Path::new(&format!("/proc/{helper_pid}")).exists(),
        "the direct helper {helper_pid} must be killed and reaped"
    );
    let descendant_pid = recorded_pid(&descendant_pid_file);
    // The failed raw group signal is why the descendant can survive; kill
    // it so the test leaves nothing behind.
    drop(
        Command::new("/bin/kill")
            .args(["-s", "KILL", &descendant_pid])
            .status(),
    );
    for _ in 0..200 {
        if !std::path::Path::new(&format!("/proc/{descendant_pid}")).exists() {
            break;
        }
        std::thread::sleep(SIGNAL_POLL_INTERVAL);
    }
    assert!(
        !std::path::Path::new(&format!("/proc/{descendant_pid}")).exists(),
        "the descendant must be gone after the test cleans it up"
    );
}
