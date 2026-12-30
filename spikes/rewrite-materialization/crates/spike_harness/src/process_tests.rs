//! Unit tests for the bounded backend process runner.
//!
//! These cover stream capping, reaping, spawn failures, and the shared
//! deadline that also bounds draining an inherited pipe.

use std::{
    process::{Command, Stdio},
    time::{Duration, Instant},
};

use camino::{Utf8Path, Utf8PathBuf};

use super::{
    BackendCall,
    BackendName,
    CommandFailure,
    DEADLINE,
    read_capped,
    run_backend,
    run_backend_call,
    wait_for_exit,
};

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
    let mut child = Command::new("true")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("`true` must be startable");
    let started = Instant::now();
    wait_for_exit(&mut child, started, DEADLINE).expect("a fast child must be reaped");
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
