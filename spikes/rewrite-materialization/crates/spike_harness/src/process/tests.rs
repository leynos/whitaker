//! Unit tests for the bounded backend process runner.
//!
//! These cover stream capping, early cap reporting, process-tree termination,
//! regular outcome reading, reaping, spawn failures, and the shared deadline
//! that also bounds draining an inherited pipe.

use std::{
    process::Command,
    time::{Duration, Instant},
};

use camino::{Utf8Path, Utf8PathBuf};

#[cfg(unix)]
use super::terminate_with_timeout;
use super::{
    BackendCall,
    BackendName,
    CommandFailure,
    DEADLINE,
    STREAM_CAP,
    read_capped,
    run_backend,
    run_backend_call,
    run_command,
};

#[cfg(unix)]
fn make_executable(path: &std::path::Path) {
    let mut permissions = std::fs::metadata(path)
        .expect("the test script metadata must be readable")
        .permissions();
    std::os::unix::fs::PermissionsExt::set_mode(&mut permissions, 0o755);
    std::fs::set_permissions(path, permissions).expect("the test script must be executable");
}

/// Return a slice of `'x'` bytes.
fn bytes_of(length: usize) -> Vec<u8> { vec![b'x'; length] }

#[test]
fn a_stream_exactly_at_the_cap_is_accepted() {
    let input = bytes_of(64);
    let accepted =
        read_capped("stdout", input.as_slice(), 64).expect("a stream at the cap must be accepted");
    assert_eq!(accepted, input, "the accepted bytes must be the input's");
}

#[test]
fn a_stream_one_byte_over_the_cap_is_refused() {
    let input = bytes_of(65);
    let violation = read_capped("stderr", input.as_slice(), 64)
        .expect_err("a stream over the cap must be refused");
    assert!(
        matches!(
            violation,
            CommandFailure::CapExceeded {
                stream: "stderr",
                cap: 64
            }
        ),
        "the refusal must be a cap breach on stderr, got {violation:?}"
    );
    assert!(
        violation.cause().contains("stderr"),
        "the refusal must name the stream, got {violation:?}"
    );
}

#[test]
fn a_finished_child_is_reaped_without_waiting_for_the_deadline() {
    let started = Instant::now();
    let outcome = run_command(Command::new("true"), DEADLINE, STREAM_CAP)
        .expect("a fast child must be reaped");
    assert!(
        outcome.exit_status.success(),
        "`true` must exit successfully, got {:?}",
        outcome.exit_status
    );
    assert!(
        started.elapsed() < DEADLINE,
        "the poll loop must notice an exit before the deadline"
    );
}

#[test]
fn a_child_that_cannot_start_names_the_backend() {
    let violation = run_backend(
        BackendName::new("double-missing"),
        Utf8Path::new("/nonexistent/rewrite-spike"),
        &[],
        Utf8Path::new("/tmp/unused-outcome.json"),
    )
    .expect_err("a missing executable must be reported");
    assert_eq!(
        violation.diagnostic_key(),
        "spike.harness.process.spawn",
        "the refusal must be a spawn failure"
    );
    assert!(
        violation.to_string().contains("double-missing"),
        "the refusal must name the backend, got {violation}"
    );
}

#[test]
fn a_descendant_holding_the_pipe_cannot_outlive_the_deadline() {
    // A background descendant inherits stdout/stderr and keeps the pipe open
    // after the direct child exits. Stream collection must still stop at the
    // deadline instead of hanging indefinitely.
    let directory = tempfile::tempdir().expect("a temporary directory must be creatable");
    let outcome = Utf8PathBuf::from_path_buf(directory.path().join("outcome.json"))
        .expect("the temporary path must be UTF-8");
    let started = Instant::now();
    let arguments = [String::from("-c"), String::from("(sleep 3) & exit 0")];
    let violation = run_backend_call(
        &BackendCall {
            backend: BackendName::new("double-hanging"),
            executable: Utf8Path::new("/bin/sh"),
            arguments: &arguments,
            outcome_path: &outcome,
        },
        Duration::from_millis(150),
    )
    .expect_err("a descendant holding the pipe must trip the deadline");
    let elapsed = started.elapsed();
    assert!(
        elapsed < Duration::from_secs(2),
        "stream collection must stop at the deadline, took {elapsed:?}"
    );
    assert_eq!(
        violation.diagnostic_key(),
        "spike.harness.process.deadline",
        "the refusal must be a deadline breach"
    );
}

#[cfg(unix)]
#[test]
fn a_stream_cap_breach_is_reported_before_a_hanging_child_times_out() {
    // The shell writes well over the cap to stderr and then sleeps. The
    // runner must report the cap breach as soon as the reader observes it,
    // rather than waiting for the child to exit or the deadline to expire.
    let script =
        "i=0; while [ \"$i\" -lt 100 ]; do printf '%01000d' 0 >&2; i=$((i+1)); done; sleep 5";
    let mut command = Command::new("/bin/sh");
    command.args(["-c", script]);
    let started = Instant::now();
    let violation = run_command(command, Duration::from_secs(5), 64)
        .expect_err("a flooding child must be refused");
    assert!(
        matches!(
            violation,
            CommandFailure::CapExceeded {
                stream: "stderr",
                cap: 64
            }
        ),
        "the cap breach must be reported as such, got {violation:?}"
    );
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "the cap breach must be reported before the deadline, took {:?}",
        started.elapsed()
    );
}

#[cfg(target_os = "linux")]
#[test]
fn a_timed_out_command_terminates_its_descendants() {
    let directory = tempfile::tempdir().expect("a temporary directory must be creatable");
    let pid_file = directory.path().join("descendant.pid");
    let script = "sleep 30 & echo $! > \"$1\"; wait";
    let mut command = Command::new("/bin/sh");
    command.args([
        "-c",
        script,
        "sh",
        pid_file.to_str().expect("the pid path must be UTF-8"),
    ]);
    let violation = run_command(command, Duration::from_millis(400), STREAM_CAP)
        .expect_err("a waiting child must trip the deadline");
    assert!(
        matches!(violation, CommandFailure::Deadline { .. }),
        "the refusal must be a deadline, got {violation:?}"
    );
    let pid = std::fs::read_to_string(&pid_file)
        .expect("the descendant must have recorded its pid")
        .trim()
        .to_owned();
    let proc_path = format!("/proc/{pid}");
    let mut gone = false;
    for _ in 0..200 {
        if !std::path::Path::new(&proc_path).exists() {
            gone = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(
        gone,
        "the timed-out descendant {pid} must not survive the process group"
    );
}

#[cfg(unix)]
#[test]
fn a_stalled_signal_program_cannot_hold_up_cleanup() {
    // Control both signal attempts directly: `/bin/kill` fails and the
    // fallback stalls. The terminate path must return within the bound and
    // still kill and reap its direct child, without recursing into another
    // signal program.
    let directory = tempfile::tempdir().expect("a temporary directory must be creatable");
    let pid_file = directory.path().join("stalled-kill.pid");
    let child_pid_file = directory.path().join("child.pid");
    let fake_kill = directory.path().join("kill");
    std::fs::write(
        &fake_kill,
        format!(
            "#!/bin/sh\necho $$ > '{}'\nexec sleep 30\n",
            pid_file.display()
        ),
    )
    .expect("the stalled fake kill must be written");
    make_executable(&fake_kill);
    let failing_kill = directory.path().join("kill-fails");
    std::fs::write(&failing_kill, "#!/bin/sh\nexit 1\n")
        .expect("the failing fake kill must be written");
    make_executable(&failing_kill);
    let mut command = Command::new("/bin/sh");
    command
        .args([
            "-c",
            &format!("echo $$ > '{}'; exec sleep 30", child_pid_file.display()),
        ])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    let mut child = command.spawn().expect("the sleeping child must spawn");
    let started = Instant::now();
    let warning = terminate_with_timeout(
        &mut child,
        &[failing_kill.as_path(), fake_kill.as_path()],
        Duration::from_millis(100),
    )
    .expect("both failed signal attempts must produce a diagnostic");
    let elapsed = started.elapsed();
    assert!(
        elapsed < Duration::from_secs(2),
        "a stalled signal program must not hold up cleanup, took {elapsed:?}"
    );
    assert!(
        warning.contains("exited with") && warning.contains("did not exit within"),
        "the cleanup diagnostic must report both attempts, got `{warning}`"
    );
    let child_pid = std::fs::read_to_string(&child_pid_file)
        .expect("the child must have recorded its pid")
        .trim()
        .to_owned();
    assert!(
        !std::path::Path::new(&format!("/proc/{child_pid}")).exists(),
        "the direct child {child_pid} must be killed and reaped despite stalled signalling"
    );
    let stalled_pid = std::fs::read_to_string(&pid_file)
        .expect("the stalled kill must have recorded its pid")
        .trim()
        .to_owned();
    assert!(
        !std::path::Path::new(&format!("/proc/{stalled_pid}")).exists(),
        "the stalled kill program {stalled_pid} must be killed and reaped"
    );
}

#[cfg(unix)]
#[test]
fn a_non_regular_outcome_is_refused_without_blocking() {
    let directory = tempfile::tempdir().expect("a temporary directory must be creatable");
    let outcome = Utf8PathBuf::from_path_buf(directory.path().join("outcome.json"))
        .expect("the temporary path must be UTF-8");
    // `build_command` appends `--outcome <path>`, so for `sh -c script` the
    // path arrives as `$1`.
    let arguments = [String::from("-c"), String::from("mkfifo \"$1\"")];
    let started = Instant::now();
    let violation = run_backend(
        BackendName::new("double-fifo"),
        Utf8Path::new("/bin/sh"),
        &arguments,
        &outcome,
    )
    .expect_err("a FIFO outcome must be refused");
    assert_eq!(
        violation.diagnostic_key(),
        "spike.harness.outcome.malformed",
        "a non-regular outcome must be malformed, got {violation}"
    );
    assert!(
        violation.to_string().contains("regular file"),
        "the refusal must name the regular-file requirement, got {violation}"
    );
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "refusing a FIFO must not block, took {:?}",
        started.elapsed()
    );
}

#[cfg(unix)]
#[test]
fn an_oversized_outcome_file_is_refused() {
    let directory = tempfile::tempdir().expect("a temporary directory must be creatable");
    let outcome = Utf8PathBuf::from_path_buf(directory.path().join("outcome.json"))
        .expect("the temporary path must be UTF-8");
    let arguments = [
        String::from("-c"),
        String::from("dd if=/dev/zero of=\"$1\" bs=1024 count=1100 2>/dev/null"),
    ];
    let violation = run_backend(
        BackendName::new("double-oversized"),
        Utf8Path::new("/bin/sh"),
        &arguments,
        &outcome,
    )
    .expect_err("an oversized outcome must be refused");
    assert_eq!(
        violation.diagnostic_key(),
        "spike.harness.process.cap",
        "an oversized outcome must be a cap breach, got {violation}"
    );
    assert!(
        violation.to_string().contains("outcome file"),
        "the refusal must name the outcome file, got {violation}"
    );
}
