//! Bounded reading of a backend's outcome file.
//!
//! The outcome path is controlled by the backend process, so a surviving
//! descendant can swap it after any check. On Unix the path is first inspected
//! without following symlinks, then opened relative to its parent directory
//! with a non-blocking `cap_std` open; the opened descriptor's device and inode
//! must match the inspected regular file and the name must still be that same
//! regular file after the open. `cap-std` may resolve an in-directory relative
//! symlink during the open, so no-follow is enforced by comparing the opened
//! and re-inspected descriptor rather than by the open flags alone: a swap to
//! another file, a FIFO, or a symlink present at re-inspection is refused, and
//! no other inode is ever read. At most one byte past [`OUTCOME_CAP`] is read
//! on a helper thread joined against the shared deadline.

use std::{
    io::Read,
    thread,
    time::{Duration, Instant},
};

use camino::Utf8Path;
#[cfg(unix)]
use cap_fs_ext::OpenOptionsSyncExt as _;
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
/// open; the opened descriptor and the re-inspected name must both match the
/// inspected regular file, so a path replaced after the backend exits cannot
/// redirect the read to another inode or block it.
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
/// with the inspected device and inode, and the name must still inspect as
/// that same regular file; a swap to another file, a symlink, or a FIFO after
/// inspection is refused, and the read is never redirected.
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
/// match the inspected regular file's device and inode. `cap-std` may resolve
/// an in-directory relative symlink during the open, so the name is inspected
/// again after the open and must still be a regular file with the inspected
/// device and inode; a symlink to the renamed inspected file is refused there.
/// A concurrent swap that occurs after that re-inspection but before the read
/// cannot redirect the already-open descriptor, which still names the
/// inspected inode.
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
    // `cap-std` does not put non-blocking in its own API; `cap-fs-ext` adds
    // it. Without it, a FIFO swapped in after `symlink_metadata` would block
    // the open on a helper thread the deadline could not interrupt.
    options.nonblock(true);
    let opened = match parent.open_with(name, &options) {
        Ok(opened) => opened,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) if is_escape_refusal(&error) => return Err(OutcomeFailure::NotRegular),
        Err(error) => return Err(OutcomeFailure::Io(error)),
    };
    let after = opened.metadata().map_err(OutcomeFailure::Io)?;
    if !is_same_regular_file(before, &after) {
        return Err(OutcomeFailure::NotRegular);
    }
    if !still_same_file(parent, name, before)? {
        return Err(OutcomeFailure::NotRegular);
    }
    Ok(Some(opened.into_std()))
}

/// Return whether `name` still inspects as the same regular file as `before`.
///
/// A missing name, a symlink, or a different inode is a non-regular outcome;
/// other inspection errors are I/O failures.
#[cfg(unix)]
fn still_same_file(parent: &Dir, name: &str, before: &Metadata) -> Result<bool, OutcomeFailure> {
    match parent.symlink_metadata(name) {
        Ok(current) => Ok(is_same_regular_file(before, &current)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(OutcomeFailure::Io(error)),
    }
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
mod tests;
