//! Bounded child-process execution shared by backend runs and compiler calls.
//!
//! A backend is a separate executable, so a panic, a hang, or a flood of
//! output cannot take the harness with it. That protection is only real if the
//! harness bounds what it will read and how long it will wait, so this module
//! enforces three caps and one deadline for a backend:
//!
//! - the outcome file at [`OUTCOME_CAP`] bytes;
//! - each of standard output and standard error at [`STREAM_CAP`] bytes; and
//! - the whole run at [`DEADLINE`], after which the child is killed and reaped.
//!
//! Every breach is a typed [`HarnessError`], never a silent truncation: a
//! truncated outcome is not a smaller outcome, it is a different one, and the
//! determinism gate compares bytes.
//!
//! The lower-level `run_command` helper is also used for nested Cargo
//! compiles, so a stalled compiler is bounded by the same deadline and stream
//! collection discipline as a backend. The streams are drained on their own
//! threads while the parent polls. A child that writes more than a pipe buffer
//! would otherwise block for ever waiting for a reader, and the deadline would
//! report a hang that was really a deadlock of the harness's own making.

use std::{
    io::Read,
    path::Path,
    process::Command,
    time::{Duration, Instant},
};

use camino::Utf8Path;

use crate::spike_error::HarnessError;

mod bounded;
mod outcome;
mod terminate;

pub(crate) use bounded::run_command;
use outcome::read_outcome;
#[cfg(all(test, unix))]
use terminate::terminate_with_timeout;

/// The largest outcome file the harness will read.
pub const OUTCOME_CAP: usize = 1024 * 1024;

/// The largest amount of standard output or standard error the harness keeps.
pub const STREAM_CAP: usize = 64 * 1024;

/// How long a backend process may run before it is killed.
pub const DEADLINE: Duration = Duration::from_mins(1);

/// How often the runner checks whether the child has exited.
pub(super) const POLL_INTERVAL: Duration = Duration::from_millis(5);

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

/// Why a bounded command did not finish normally.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum CommandFailure {
    /// The child could not be started.
    Spawn {
        /// The operating system's message.
        message: String,
    },
    /// The command exceeded its deadline.
    Deadline {
        /// The deadline, in seconds.
        seconds: u64,
    },
    /// A stream exceeded its cap.
    CapExceeded {
        /// Which stream.
        stream: &'static str,
        /// The cap, in bytes.
        cap: usize,
    },
    /// A stream reader failed or panicked.
    Reader {
        /// The failure message.
        message: String,
    },
    /// A failed command also could not be fully cleaned up.
    Cleanup {
        /// The original failure followed by the cleanup diagnostic.
        message: String,
    },
}

impl CommandFailure {
    /// Render this failure as a human-readable cause.
    #[must_use]
    pub(crate) fn cause(&self) -> String {
        match self {
            Self::Spawn { message } => format!("the command could not be started: {message}"),
            Self::Deadline { seconds } => {
                format!("the command did not finish within the {seconds}-second deadline")
            }
            Self::CapExceeded { stream, cap } => {
                format!("the command exceeded the {cap}-byte cap on {stream}")
            }
            Self::Reader { message } => format!("cannot read the command output: {message}"),
            Self::Cleanup { message } => message.clone(),
        }
    }

    /// Map a command failure onto the backend-shaped harness error.
    fn into_harness(self, backend: BackendName<'_>) -> HarnessError {
        match self {
            Self::Spawn { message } | Self::Reader { message } => HarnessError::Spawn {
                backend: String::from(backend.as_str()),
                message,
            },
            Self::Deadline { seconds } => HarnessError::Deadline {
                backend: String::from(backend.as_str()),
                seconds,
            },
            Self::CapExceeded { stream, cap } => HarnessError::CapExceeded {
                backend: String::from(backend.as_str()),
                stream,
                cap,
            },
            Self::Cleanup { message } => HarnessError::Cleanup {
                backend: String::from(backend.as_str()),
                message,
            },
        }
    }
}

/// What a bounded command produced.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CommandOutcome {
    /// The capped standard output.
    pub(crate) stdout: Vec<u8>,
    /// The capped standard error.
    pub(crate) stderr: Vec<u8>,
    /// The child's exit status.
    pub(crate) exit_status: std::process::ExitStatus,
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
    run_backend_call(
        &BackendCall {
            backend,
            executable,
            arguments,
            outcome_path,
        },
        DEADLINE,
    )
}

/// One backend invocation's complete command specification.
pub(crate) struct BackendCall<'a> {
    /// The registry name used in diagnostics.
    pub(crate) backend: BackendName<'a>,
    /// The backend executable.
    pub(crate) executable: &'a Utf8Path,
    /// The arguments passed verbatim.
    pub(crate) arguments: &'a [String],
    /// Where the backend writes its outcome file.
    pub(crate) outcome_path: &'a Utf8Path,
}

/// Run a backend process once with an explicit deadline.
///
/// The production entry point uses [`DEADLINE`]; tests use the same path with
/// a short deadline to prove that stream collection is bounded too.
fn run_backend_call(
    call: &BackendCall<'_>,
    deadline: Duration,
) -> Result<ProcessOutcome, HarnessError> {
    if call.outcome_path.exists() {
        std::fs::remove_file(call.outcome_path)
            .map_err(|error| HarnessError::write(call.outcome_path, error))?;
    }
    let command = build_command(call.executable, call.arguments, call.outcome_path);
    let started = Instant::now();
    let outcome = bounded::run_command_from(command, started, deadline, STREAM_CAP)
        .map_err(|failure| failure.into_harness(call.backend))?;
    let outcome_bytes = read_outcome(call.backend, call.outcome_path, started, deadline)?;
    Ok(ProcessOutcome {
        outcome_bytes,
        exit_status: outcome.exit_status.to_string(),
        exit_code: outcome.exit_status.code(),
        stderr: String::from_utf8_lossy(&outcome.stderr).into_owned(),
    })
}

/// Build the backend command with its environment scrubbed.
fn build_command(executable: &Utf8Path, arguments: &[String], outcome_path: &Utf8Path) -> Command {
    let mut command = Command::new(Path::new(executable.as_str()));
    command
        .args(arguments)
        .arg("--outcome")
        .arg(outcome_path.as_str())
        // A backend's own diagnostics are noise here, and `RUST_LOG` would
        // make its output depend on the caller's environment, which the
        // determinism gate would then read as a divergence.
        .env("RUST_BACKTRACE", "0")
        .env_remove("RUST_LOG");
    command
}

/// Read at most `cap` bytes from `reader`, refusing more.
pub(super) fn read_capped<R: Read>(
    stream: &'static str,
    reader: R,
    cap: usize,
) -> Result<Vec<u8>, CommandFailure> {
    let mut buffer = Vec::new();
    // `take` bounds the read; the extra byte distinguishes "exactly the cap"
    // from "more than the cap" without reading an unbounded stream.
    let read = reader
        .take(cap as u64 + 1)
        .read_to_end(&mut buffer)
        .map_err(|error| CommandFailure::Reader {
            message: error.to_string(),
        })?;
    if read > cap {
        return Err(CommandFailure::CapExceeded { stream, cap });
    }
    Ok(buffer)
}

#[cfg(test)]
mod tests;
