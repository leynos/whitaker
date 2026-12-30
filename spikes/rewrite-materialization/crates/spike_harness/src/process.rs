//! The bounded backend process runner.
//!
//! A backend is a separate executable, so a panic, a hang, or a flood of
//! output cannot take the harness with it. That protection is only real if the
//! harness bounds what it will read and how long it will wait, so this module
//! enforces three caps and one deadline:
//!
//! - the outcome file at [`OUTCOME_CAP`] bytes;
//! - each of standard output and standard error at [`STREAM_CAP`] bytes; and
//! - the whole run at [`DEADLINE`], after which the child is killed and reaped.
//!
//! Every breach is a typed [`HarnessError`], never a silent truncation: a
//! truncated outcome is not a smaller outcome, it is a different one, and the
//! determinism gate compares bytes.
//!
//! The streams are drained on their own threads while the parent polls. A
//! child that writes more than a pipe buffer would otherwise block for ever
//! waiting for a reader, and the deadline would report a hang that was really
//! a deadlock of the harness's own making.

use std::{
    io::Read,
    path::Path,
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};

use camino::Utf8Path;

use crate::spike_error::HarnessError;

/// The largest outcome file the harness will read.
pub const OUTCOME_CAP: usize = 1024 * 1024;

/// The largest amount of standard output or standard error the harness keeps.
pub const STREAM_CAP: usize = 64 * 1024;

/// How long a backend process may run before it is killed.
pub const DEADLINE: Duration = Duration::from_mins(1);

/// How often the runner checks whether the child has exited.
const POLL_INTERVAL: Duration = Duration::from_millis(5);

/// A backend's registry name, as it appears in every process diagnostic.
///
/// Wrapping the name keeps a bare `&str` from travelling through every helper
/// and makes the argument's origin explicit at each call site.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BackendName<'a>(&'a str);

impl<'a> BackendName<'a> {
    /// Name the backend `name`.
    #[must_use]
    pub const fn new(name: &'a str) -> Self { Self(name) }

    /// Return the name as a string slice.
    #[must_use]
    pub const fn as_str(&self) -> &'a str { self.0 }
}

/// What one backend process produced.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProcessOutcome {
    /// The bytes of the outcome file, or `None` when the child wrote none.
    pub outcome_bytes: Option<Vec<u8>>,
    /// The child's exit status, rendered.
    pub exit_status: String,
    /// The child's exit code, when it exited normally.
    pub exit_code: Option<i32>,
    /// The captured standard error, for a diagnostic when something failed.
    pub stderr: String,
}

impl ProcessOutcome {
    /// Return whether the child exited successfully.
    #[must_use]
    pub fn succeeded(&self) -> bool { self.exit_code == Some(0) }
}

/// Run a backend process once and return what it produced.
///
/// The command is fully specified by the caller: the harness never guesses an
/// executable name, and the arguments are passed as a slice so no shell can
/// interpret them.
///
/// # Errors
///
/// Returns [`HarnessError::Spawn`] when the process cannot start,
/// [`HarnessError::Deadline`] when it outlives [`DEADLINE`],
/// [`HarnessError::CapExceeded`] when a stream outgrows [`STREAM_CAP`] or the
/// outcome file outgrows [`OUTCOME_CAP`], and [`HarnessError::Read`] when the
/// outcome file cannot be read.
pub fn run_backend(
    backend: BackendName<'_>,
    executable: &Utf8Path,
    arguments: &[String],
    outcome_path: &Utf8Path,
) -> Result<ProcessOutcome, HarnessError> {
    if outcome_path.exists() {
        std::fs::remove_file(outcome_path)
            .map_err(|error| HarnessError::write(outcome_path, error))?;
    }
    let mut child = spawn(backend, executable, arguments, outcome_path)?;
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let stdout_name = String::from(backend.as_str());
    let stdout_reader = stdout.map(|pipe| {
        thread::spawn(move || {
            read_capped(
                BackendName::new(stdout_name.as_str()),
                "stdout",
                pipe,
                STREAM_CAP,
            )
        })
    });
    let stderr_name = String::from(backend.as_str());
    let stderr_reader = stderr.map(|pipe| {
        thread::spawn(move || {
            read_capped(
                BackendName::new(stderr_name.as_str()),
                "stderr",
                pipe,
                STREAM_CAP,
            )
        })
    });
    wait_for_exit(backend, &mut child)?;
    let exit_status = child.wait().map_err(|error| HarnessError::Spawn {
        backend: String::from(backend.as_str()),
        message: error.to_string(),
    })?;
    let stderr_text = join_reader(backend, stderr_reader)?;
    join_reader(backend, stdout_reader)?;
    let outcome_bytes = read_outcome(backend, outcome_path)?;
    Ok(ProcessOutcome {
        outcome_bytes,
        exit_status: exit_status.to_string(),
        exit_code: exit_status.code(),
        stderr: String::from_utf8_lossy(&stderr_text).into_owned(),
    })
}

/// Wait for a stream reader, turning a panic into a typed failure.
fn join_reader(
    backend: BackendName<'_>,
    reader: Option<thread::JoinHandle<Result<Vec<u8>, HarnessError>>>,
) -> Result<Vec<u8>, HarnessError> {
    let Some(handle) = reader else {
        return Ok(Vec::new());
    };
    handle.join().map_err(|_| HarnessError::Spawn {
        backend: String::from(backend.as_str()),
        message: String::from("the stream reader panicked"),
    })?
}

/// Start the child with its output captured and its environment scrubbed.
fn spawn(
    backend: BackendName<'_>,
    executable: &Utf8Path,
    arguments: &[String],
    outcome_path: &Utf8Path,
) -> Result<Child, HarnessError> {
    Command::new(Path::new(executable.as_str()))
        .args(arguments)
        .arg("--outcome")
        .arg(outcome_path.as_str())
        // A backend's own diagnostics are noise here, and `RUST_LOG` would
        // make its output depend on the caller's environment, which the
        // determinism gate would then read as a divergence.
        .env("RUST_BACKTRACE", "0")
        .env_remove("RUST_LOG")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| HarnessError::Spawn {
            backend: String::from(backend.as_str()),
            message: error.to_string(),
        })
}

/// Poll until the child exits or the deadline expires, then reap it.
fn wait_for_exit(backend: BackendName<'_>, child: &mut Child) -> Result<(), HarnessError> {
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => return Ok(()),
            Ok(None) if started.elapsed() >= DEADLINE => {
                // Killing and reaping is the only way to be sure the child is
                // gone: a dropped `Child` leaves it running.
                drop(child.kill());
                drop(child.wait());
                return Err(HarnessError::Deadline {
                    backend: String::from(backend.as_str()),
                    seconds: DEADLINE.as_secs(),
                });
            }
            Ok(None) => thread::sleep(POLL_INTERVAL),
            Err(error) => {
                return Err(HarnessError::Spawn {
                    backend: String::from(backend.as_str()),
                    message: error.to_string(),
                });
            }
        }
    }
}

/// Read the outcome file, refusing one larger than [`OUTCOME_CAP`].
fn read_outcome(
    backend: BackendName<'_>,
    outcome_path: &Utf8Path,
) -> Result<Option<Vec<u8>>, HarnessError> {
    if !outcome_path.exists() {
        return Ok(None);
    }
    let metadata =
        std::fs::metadata(outcome_path).map_err(|error| HarnessError::read(outcome_path, error))?;
    if metadata.len() > OUTCOME_CAP as u64 {
        return Err(HarnessError::CapExceeded {
            backend: String::from(backend.as_str()),
            stream: "outcome file",
            cap: OUTCOME_CAP,
        });
    }
    std::fs::read(outcome_path)
        .map(Some)
        .map_err(|error| HarnessError::read(outcome_path, error))
}

/// Read at most `cap` bytes from `reader`, refusing more.
fn read_capped<R: Read>(
    backend: BackendName<'_>,
    stream: &'static str,
    reader: R,
    cap: usize,
) -> Result<Vec<u8>, HarnessError> {
    let mut buffer = Vec::new();
    // `take` bounds the read; the extra byte distinguishes "exactly the cap"
    // from "more than the cap" without reading an unbounded stream.
    let read = reader
        .take(cap as u64 + 1)
        .read_to_end(&mut buffer)
        .map_err(|error| HarnessError::Spawn {
            backend: String::from(backend.as_str()),
            message: error.to_string(),
        })?;
    if read > cap {
        return Err(HarnessError::CapExceeded {
            backend: String::from(backend.as_str()),
            stream,
            cap,
        });
    }
    Ok(buffer)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stream_exactly_at_the_cap_is_accepted() {
        let input = vec![b'x'; 64];
        let accepted = read_capped(
            BackendName::new("double-replay"),
            "stdout",
            input.as_slice(),
            64,
        )
        .expect("a stream at the cap must be accepted");
        assert_eq!(accepted, input, "the accepted bytes must be the input's");
    }

    #[test]
    fn a_stream_one_byte_over_the_cap_is_refused() {
        let input = vec![b'x'; 65];
        let violation = read_capped(
            BackendName::new("double-flooding"),
            "stderr",
            input.as_slice(),
            64,
        )
        .expect_err("a stream over the cap must be refused");
        assert_eq!(
            violation.diagnostic_key(),
            "spike.harness.process.cap",
            "the refusal must be a cap breach"
        );
        assert!(
            violation.to_string().contains("stderr"),
            "the refusal must name the stream, got {violation}"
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
        wait_for_exit(BackendName::new("double-replay"), &mut child)
            .expect("a fast child must be reaped");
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
}
