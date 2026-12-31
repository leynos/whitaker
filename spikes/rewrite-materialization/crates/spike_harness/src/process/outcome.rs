//! Bounded reading of a backend's outcome file.
//!
//! The outcome path is controlled by the backend process, so a surviving
//! descendant can swap it after any check. On Unix the path is first inspected
//! without following symlinks, then opened relative to its parent directory
//! with a non-blocking `cap_std` open; the opened descriptor's device and inode
//! must match the inspected regular file, so a symlink, FIFO, or replacement
//! path is refused. At most one byte past [`OUTCOME_CAP`] is read on a helper
//! thread joined against the shared deadline.

use std::{
    io::Read,
    thread,
    time::{Duration, Instant},
};

use camino::Utf8Path;
#[cfg(unix)]
use cap_std::{
    ambient_authority,
    fs::{Dir, Metadata, MetadataExt as _, OpenOptions},
};

use super::{BackendName, OUTCOME_CAP, bounded};
use crate::spike_error::HarnessError;

/// Read the outcome file, refusing a non-regular, oversized, or slow-to-read
/// outcome.
///
/// On Unix the path is inspected without following symlinks and opened
/// relative to its parent directory through `cap_std`, with a non-blocking
/// open; the opened descriptor must match the inspected regular file, so a
/// path replaced after the backend exits cannot redirect the read or block it.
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
    if !metadata.is_file() {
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
///
/// On Unix the parent directory is opened as a capability, the path is
/// inspected without following symlinks, and the file is opened relative to
/// the parent with `O_NONBLOCK`. The opened descriptor must be a regular file
/// with the inspected device and inode; a symlink or FIFO swapped in after the
/// inspection fails that comparison or the non-blocking open, and the read is
/// never redirected.
#[cfg(unix)]
fn open_outcome(path: &Utf8Path) -> Result<Option<std::fs::File>, OutcomeFailure> {
    let (directory, name) = parent_and_name(path);
    let parent = match Dir::open_ambient_dir(&directory, ambient_authority()) {
        Ok(parent) => parent,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(OutcomeFailure::Io(error)),
    };
    let before = match parent.symlink_metadata(name) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(OutcomeFailure::Io(error)),
    };
    open_inspected(&parent, name, &before)
}

/// Open the inspected path and require it to still be the inspected file.
///
/// A path swapped after inspection can become a symlink or a FIFO; the
/// non-blocking open never hangs on the FIFO, and the opened descriptor must
/// match the inspected regular file's device and inode.
#[cfg(unix)]
fn open_inspected(
    parent: &Dir,
    name: &str,
    before: &Metadata,
) -> Result<Option<std::fs::File>, OutcomeFailure> {
    if !before.is_file() {
        return Err(OutcomeFailure::NotRegular);
    }
    let mut options = OpenOptions::new();
    options.read(true);
    // `cap-std` exposes non-blocking only through this hidden extension helper.
    // Without it, a FIFO swapped in after `symlink_metadata` would block the
    // open on a helper thread the deadline could not interrupt.
    options._cap_fs_ext_nonblock(true);
    let opened = match parent.open_with(name, &options) {
        Ok(opened) => opened,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) if is_escape_refusal(&error) => return Err(OutcomeFailure::NotRegular),
        Err(error) => return Err(OutcomeFailure::Io(error)),
    };
    let after = opened.metadata().map_err(OutcomeFailure::Io)?;
    if !is_same_regular_file(&before, &after) {
        return Err(OutcomeFailure::NotRegular);
    }
    Ok(Some(opened.into_std()))
}

/// Return whether the opened descriptor is the same regular file as inspected.
#[cfg(unix)]
fn is_same_regular_file(before: &Metadata, after: &Metadata) -> bool {
    after.is_file() && after.dev() == before.dev() && after.ino() == before.ino()
}

/// Return whether `error` is `cap-std` refusing a symlink that escapes its
/// parent directory or loops.
///
/// `cap-std` resolves symlinks during `open_with` and reports an escaping
/// target as a synthesized permission error with no underlying OS code; a
/// real permission failure from the kernel carries `EACCES`. A symlink cycle
/// or the expansion limit surfaces as `ELOOP` (40 on Linux, 62 on macOS and
/// the BSDs, 90 on MIPS). A path that became such a symlink between inspection
/// and open is a non-regular outcome, not an I/O failure.
#[cfg(unix)]
fn is_escape_refusal(error: &std::io::Error) -> bool {
    let is_loop = |code| error.raw_os_error() == Some(code);
    is_loop(40)
        || is_loop(62)
        || is_loop(90)
        || (error.kind() == std::io::ErrorKind::PermissionDenied && error.raw_os_error().is_none())
}

/// Open the parent directory path and return it with the outcome's file name.
#[cfg(unix)]
fn parent_and_name(path: &Utf8Path) -> (camino::Utf8PathBuf, &str) {
    let parent = path
        .parent()
        .filter(|parent| !parent.as_str().is_empty())
        .unwrap_or_else(|| Utf8Path::new("."));
    let name = path.file_name().unwrap_or(path.as_str());
    (parent.to_path_buf(), name)
}

/// Off Unix there is no no-follow flag; open plainly.
#[cfg(not(unix))]
fn open_outcome(path: &Utf8Path) -> Result<Option<std::fs::File>, OutcomeFailure> {
    match std::fs::File::open(path) {
        Ok(file) => Ok(Some(file)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(OutcomeFailure::Io(error)),
    }
}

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
    fn a_relative_symlink_after_inspection_is_refused_as_non_regular() {
        let directory = tempfile::tempdir().expect("a temporary directory must be creatable");
        let outcome = directory.path().join("outcome.json");
        let target = directory.path().join("target.json");
        let swap = directory.path().join("swap.json");
        std::fs::write(&outcome, b"agreed").expect("the outcome must be writable");
        std::fs::write(&target, b"sentinel").expect("the target must be writable");
        let parent = Dir::open_ambient_dir(directory.path(), ambient_authority())
            .expect("the parent directory must open");
        let before = parent
            .symlink_metadata("outcome.json")
            .expect("the outcome must stat");
        symlink_file(std::path::Path::new("target.json"), &swap);
        std::fs::rename(&swap, &outcome).expect("the symlink swap must land");
        let violation = open_inspected(&parent, "outcome.json", &before)
            .expect_err("a swapped symlink is refused");
        assert!(
            matches!(violation, OutcomeFailure::NotRegular),
            "a swapped relative symlink must be a non-regular refusal, not `{violation:?}`"
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_fifo_after_inspection_is_refused_without_blocking() {
        let directory = tempfile::tempdir().expect("a temporary directory must be creatable");
        let outcome = directory.path().join("outcome.json");
        let fifo = directory.path().join("swap.fifo");
        std::fs::write(&outcome, b"agreed").expect("the outcome must be writable");
        let status = std::process::Command::new("mkfifo")
            .arg(&fifo)
            .status()
            .expect("mkfifo must run");
        assert!(status.success(), "mkfifo must create the FIFO");
        let parent = Dir::open_ambient_dir(directory.path(), ambient_authority())
            .expect("the parent directory must open");
        let before = parent
            .symlink_metadata("outcome.json")
            .expect("the outcome must stat");
        std::fs::rename(&fifo, &outcome).expect("the FIFO swap must land");
        let started = Instant::now();
        let violation = open_inspected(&parent, "outcome.json", &before)
            .expect_err("a swapped FIFO is refused");
        assert!(
            matches!(violation, OutcomeFailure::NotRegular),
            "a swapped FIFO must be a non-regular refusal, not `{violation:?}`"
        );
        assert!(
            started.elapsed() < Duration::from_secs(1),
            "the non-blocking open must not wait on the swapped FIFO"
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
