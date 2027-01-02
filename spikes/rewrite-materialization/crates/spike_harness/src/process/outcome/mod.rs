//! Bounded reading of a backend's outcome file.
//!
//! The outcome path is controlled by the backend process, so a surviving
//! descendant can swap it after any check. On Unix the path is opened relative
//! to its parent directory with `FollowSymlinks::No` and a non-blocking
//! `cap_std`/`cap-fs-ext` capability open, and that opened handle is the
//! authoritative inspection: a symbolic link at the name is refused by the
//! kernel instead of followed, and a FIFO is refused without blocking. The
//! opened descriptor is required to be a regular file, and the name must still
//! name the same regular file (same device and inode) after the open; a
//! replacement that reuses the inode after the inspected handle was opened
//! cannot be substituted because the handle itself already names the file. A
//! concurrent swap after the re-inspection cannot redirect the already-open
//! descriptor. At most one byte past [`OUTCOME_CAP`] is read on a helper thread
//! joined against the shared deadline.

use std::{
    io::Read,
    thread,
    time::{Duration, Instant},
};

use camino::Utf8Path;
#[cfg(unix)]
use cap_fs_ext::{FollowSymlinks, OpenOptionsFollowExt as _, OpenOptionsSyncExt as _};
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
/// On Unix the path is opened without following a symbolic link, relative to
/// its parent directory, with a non-blocking `cap_std`/`cap-fs-ext` capability
/// open; the opened descriptor is the inspected handle, so a path replaced
/// after the backend exits cannot redirect the read to another inode or block
/// it.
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
/// The parent directory is opened as a capability and the file is opened
/// relative to it with `FollowSymlinks::No` and non-blocking options, so the
/// opened descriptor is the authoritative inspection: a symbolic link at the
/// name is refused by the kernel rather than followed, and a FIFO is refused
/// without blocking. The opened descriptor must be a regular file, and the
/// name must still inspect as the same regular file (same device and inode)
/// after the open; the handle is retained for the read, so a later replacement
/// cannot redirect it.
#[cfg(unix)]
fn open_outcome(path: &Utf8Path) -> Result<Option<std::fs::File>, OutcomeFailure> {
    let (directory, name) = parent_and_name(path);
    let parent = match Dir::open_ambient_dir(&directory, ambient_authority()) {
        Ok(parent) => parent,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(OutcomeFailure::Io(error)),
    };
    open_inspected(&parent, name)
}

/// Open `name` beneath `parent` and retain the inspected regular-file handle.
///
/// A symlink at the name is refused by the no-follow open itself; a FIFO is
/// refused without blocking by the non-blocking option. The opened descriptor
/// must be a regular file and the name must still inspect as the same device
/// and inode after the open. A replacement that reuses the inode after the
/// descriptor opened cannot substitute another file, because the read uses the
/// opened handle, not the name.
#[cfg(unix)]
fn open_inspected(parent: &Dir, name: &str) -> Result<Option<std::fs::File>, OutcomeFailure> {
    let mut options = OpenOptions::new();
    options.read(true);
    // Asking for no-follow makes the open authoritative: a symbolic link at
    // the name is refused by the kernel instead of being resolved.
    options.follow(FollowSymlinks::No);
    // `cap-std` does not put non-blocking in its own API; `cap-fs-ext` adds
    // it. Without it, a FIFO at the name would block the open on a helper
    // thread the deadline could not interrupt.
    options.nonblock(true);
    let opened = match parent.open_with(name, &options) {
        Ok(opened) => opened,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) if is_escape_refusal(&error) => return Err(OutcomeFailure::NotRegular),
        Err(error) => return Err(OutcomeFailure::Io(error)),
    };
    let after = opened.metadata().map_err(OutcomeFailure::Io)?;
    if !after.is_file() {
        return Err(OutcomeFailure::NotRegular);
    }
    if !still_same_file(parent, name, &after)? {
        return Err(OutcomeFailure::NotRegular);
    }
    Ok(Some(opened.into_std()))
}

/// Return whether `name` still inspects as the same regular file as `opened`.
///
/// A missing name, a symlink, or a different inode is a non-regular outcome;
/// other inspection errors are I/O failures.
#[cfg(unix)]
fn still_same_file(parent: &Dir, name: &str, opened: &Metadata) -> Result<bool, OutcomeFailure> {
    match parent.symlink_metadata(name) {
        Ok(current) => {
            Ok(current.is_file() && current.dev() == opened.dev() && current.ino() == opened.ino())
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(OutcomeFailure::Io(error)),
    }
}

/// Return whether `error` is `cap-std` refusing a symlink that escapes its
/// parent directory, loops, or a final symbolic link refused by no-follow.
///
/// `cap-std` reports an escaping target as a synthesized permission error with
/// no underlying OS code; a real permission failure from the kernel carries
/// `EACCES`. A final symbolic link refused by `FollowSymlinks::No` surfaces as
/// `ELOOP` (40 on Linux, 62 on macOS and the BSDs, 90 on MIPS), as does a
/// symlink cycle or the expansion limit.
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
