//! Bounded reading of a backend's outcome file.
//!
//! The outcome path is controlled by the backend process, so a surviving
//! descendant can swap it after any check. The file is opened once with
//! `O_NOFOLLOW | O_NONBLOCK` on Unix: a symlink is refused at the open, a FIFO
//! opens without blocking and is rejected from the opened descriptor's
//! metadata, and the opened descriptor is validated and read at most one byte
//! past [`OUTCOME_CAP`] on a helper thread joined against the shared deadline.

#[cfg(unix)]
use std::os::unix::fs::OpenOptionsExt as _;
use std::{
    io::Read,
    thread,
    time::{Duration, Instant},
};

use camino::Utf8Path;

use super::{BackendName, OUTCOME_CAP, bounded};
use crate::spike_error::HarnessError;

/// Read the outcome file, refusing a non-regular, oversized, or slow-to-read
/// outcome.
///
/// The open uses no-follow and non-blocking flags on Unix, and the descriptor
/// returned by the open is validated before any bytes are read, so a path
/// replaced after the backend exits cannot redirect the read or block it.
pub(super) fn read_outcome(
    backend: BackendName<'_>,
    outcome_path: &Utf8Path,
    started: Instant,
    deadline: Duration,
) -> Result<Option<Vec<u8>>, HarnessError> {
    let owned = outcome_path.to_owned();
    let handle = thread::spawn(move || read_outcome_file(&owned));
    match bounded::join_thread(handle, started, deadline) {
        Err(message) => Err(HarnessError::Read {
            path: outcome_path.to_owned(),
            source: std::io::Error::other(message),
        }),
        Ok(None) => Err(HarnessError::Deadline {
            backend: String::from(backend.as_str()),
            seconds: deadline.as_secs().max(1),
        }),
        Ok(Some(Ok(Some(bytes)))) => Ok(Some(bytes)),
        Ok(Some(Ok(None))) => Ok(None),
        Ok(Some(Err(OutcomeFailure::Io(error)))) => Err(HarnessError::read(outcome_path, error)),
        Ok(Some(Err(OutcomeFailure::CapExceeded))) => Err(oversized_outcome(backend)),
        Ok(Some(Err(OutcomeFailure::NotRegular))) => Err(not_regular_outcome(backend)),
    }
}

/// Why a regular outcome file could not be read.
#[derive(Debug)]
enum OutcomeFailure {
    /// An I/O error from opening or reading the file.
    Io(std::io::Error),
    /// The file grew beyond [`OUTCOME_CAP`].
    CapExceeded,
    /// The opened path was not a regular file.
    NotRegular,
}

/// Open and read a regular outcome file, enforcing [`OUTCOME_CAP`] while
/// reading.
fn read_outcome_file(path: &Utf8Path) -> Result<Option<Vec<u8>>, OutcomeFailure> {
    let Some(file) = open_outcome(path)? else {
        return Ok(None);
    };
    let metadata = file.metadata().map_err(OutcomeFailure::Io)?;
    if !metadata.file_type().is_file() {
        return Err(OutcomeFailure::NotRegular);
    }
    if metadata.len() > OUTCOME_CAP as u64 {
        return Err(OutcomeFailure::CapExceeded);
    }
    let mut bytes = Vec::new();
    let read = file
        .take(OUTCOME_CAP as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(OutcomeFailure::Io)?;
    if read > OUTCOME_CAP {
        return Err(OutcomeFailure::CapExceeded);
    }
    Ok(Some(bytes))
}

/// Open the outcome file without following a symlink or blocking on a FIFO.
fn open_outcome(path: &Utf8Path) -> Result<Option<std::fs::File>, OutcomeFailure> {
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    match options.open(path) {
        Ok(file) => Ok(Some(file)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) if is_symlink_refusal(&error) => Err(OutcomeFailure::NotRegular),
        Err(error) => Err(OutcomeFailure::Io(error)),
    }
}

/// Return whether `error` records that a symlink was refused by `O_NOFOLLOW`.
#[cfg(unix)]
fn is_symlink_refusal(error: &std::io::Error) -> bool { error.raw_os_error() == Some(libc::ELOOP) }

/// Return false off Unix, where the open has no no-follow flag.
#[cfg(not(unix))]
fn is_symlink_refusal(_error: &std::io::Error) -> bool { false }

/// Return the malformed-outcome error for a non-regular outcome path.
fn not_regular_outcome(backend: BackendName<'_>) -> HarnessError {
    HarnessError::MalformedOutcome {
        backend: String::from(backend.as_str()),
        message: String::from("the outcome path is not a regular file"),
    }
}

/// Return the cap error for an outcome file over [`OUTCOME_CAP`].
fn oversized_outcome(backend: BackendName<'_>) -> HarnessError {
    HarnessError::CapExceeded {
        backend: String::from(backend.as_str()),
        stream: "outcome file",
        cap: OUTCOME_CAP,
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::*;

    #[cfg(unix)]
    fn symlink_file(target: &std::path::Path, link: &std::path::Path) {
        std::os::unix::fs::symlink(target, link).expect("the test symlink must be creatable");
    }

    #[cfg(unix)]
    #[test]
    fn opening_a_symlink_outcome_is_refused_without_following_it() {
        let directory = tempfile::tempdir().expect("a temporary directory must be creatable");
        let target = directory.path().join("target.json");
        std::fs::write(&target, b"sentinel").expect("the target must be writable");
        let link = directory.path().join("outcome.json");
        symlink_file(&target, &link);
        let outcome = Utf8Path::from_path(&link).expect("the test path must be UTF-8");
        let violation = read_outcome_file(outcome).expect_err("a symlink must be refused");
        assert!(
            matches!(violation, OutcomeFailure::NotRegular),
            "opening a symlink must be a non-regular refusal, not `{violation:?}`"
        );
    }

    #[cfg(unix)]
    #[test]
    fn opening_a_fifo_outcome_does_not_block() {
        let directory = tempfile::tempdir().expect("a temporary directory must be creatable");
        let fifo = directory.path().join("outcome.json");
        let status = std::process::Command::new("mkfifo")
            .arg(&fifo)
            .status()
            .expect("mkfifo must run");
        assert!(status.success(), "mkfifo must create the FIFO");
        let outcome = Utf8Path::from_path(&fifo).expect("the test path must be UTF-8");
        let started = Instant::now();
        let violation = read_outcome_file(outcome).expect_err("a FIFO must be refused");
        assert!(
            matches!(violation, OutcomeFailure::NotRegular),
            "opening a FIFO must be a non-regular refusal, not `{violation:?}`"
        );
        assert!(
            started.elapsed() < Duration::from_secs(1),
            "the non-blocking open must return immediately"
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_path_swapped_to_a_symlink_is_never_followed() {
        // Race a reader against a path replacement that alternates between a
        // regular file and a symlink to another regular file. Every read must
        // return the regular bytes or refuse the symlink, never the target's.
        let directory = tempfile::tempdir().expect("a temporary directory must be creatable");
        let outcome = directory.path().join("outcome.json");
        let target = directory.path().join("target.json");
        std::fs::write(&outcome, b"agreed").expect("the outcome must be writable");
        std::fs::write(&target, b"sentinel").expect("the target must be writable");
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let thread_stop = std::sync::Arc::clone(&stop);
        let thread_outcome = outcome.clone();
        let thread_target = target.clone();
        let directory_path = directory.path().to_path_buf();
        let swapper = std::thread::spawn(move || {
            let link = directory_path.join("swap-link.json");
            let regular = directory_path.join("swap-regular.json");
            while !thread_stop.load(std::sync::atomic::Ordering::Relaxed) {
                symlink_file(&thread_target, &link);
                std::fs::rename(&link, &thread_outcome).expect("the symlink swap must land");
                std::fs::write(&regular, b"agreed").expect("the replacement must be writable");
                std::fs::rename(&regular, &thread_outcome).expect("the regular swap must land");
            }
        });
        let outcome_path = Utf8Path::from_path(&outcome).expect("the test path must be UTF-8");
        for _ in 0..100 {
            let started = Instant::now();
            let result = read_outcome(
                BackendName::new("double-racing"),
                outcome_path,
                started,
                Duration::from_secs(2),
            );
            match result {
                Ok(Some(bytes)) => assert_eq!(
                    bytes.as_slice(),
                    b"agreed",
                    "the reader must never follow the symlink to its target"
                ),
                Ok(None) => {}
                Err(error) => assert_eq!(
                    error.diagnostic_key(),
                    "spike.harness.outcome.malformed",
                    "a raced symlink must be refused as non-regular, got {error}"
                ),
            }
        }
        stop.store(true, std::sync::atomic::Ordering::Relaxed);
        swapper.join().expect("the swapping thread must finish");
    }
}
