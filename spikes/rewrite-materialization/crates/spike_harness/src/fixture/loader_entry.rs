//! Capability-relative directory entry opening with name verification.
//!
//! The loader inspects a side root or a `sources` target without following
//! links, opens the entry relative to its parent, and requires the opened
//! handle to match both the pre-open inspection identity and the name's
//! non-following metadata after the open. Binding the open to the pre-open
//! identity refuses a fallback resolver that follows a transient symbolic
//! link and whose target is then moved into the checked name before the
//! post-open check. Because the opened directory holds its identity, a
//! replacement cannot pass the check by reusing the inode while it is held.

use camino::Utf8Path;
use cap_std::fs_utf8::Dir;

use crate::{fixture::loader_open_flags, spike_error::HarnessError};

/// Why a directory entry was refused while being opened or verified.
#[derive(Debug)]
pub(super) enum EntryOpenError {
    /// The entry does not exist.
    Missing(std::io::Error),
    /// The entry is a symbolic link.
    Symlink,
    /// The entry is not a directory.
    NotDirectory,
    /// The entry is not a regular file.
    NotRegularFile,
    /// The opened directory no longer matches the entry name.
    Changed,
    /// The entry could not be read or opened.
    Io(std::io::Error),
}

/// Build open options that read the entry without following a symbolic link
/// and without blocking on a FIFO or device.
#[cfg(not(target_os = "linux"))]
fn entry_open_options() -> cap_std::fs::OpenOptions {
    let mut options = cap_std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use cap_std::fs::OpenOptionsExt as _;
        options.custom_flags(loader_open_flags::NOFOLLOW | loader_open_flags::NONBLOCK);
    }
    options
}

/// Open `name` beneath `parent` through the kernel's no-follow open.
///
/// On Linux the open goes through `/proc/self/fd/<parent-fd>/<name>` with
/// `O_NOFOLLOW | O_NONBLOCK`, so the kernel refuses a symbolic link atomically
/// and the `cap-primitives` manual resolver cannot follow a transient link
/// while a post-open identity check races it. The name is required to be one
/// ordinary component so it cannot escape the retained parent. On other
/// platforms the capability-relative open is used, with the inspection and
/// post-open identity checks below.
#[cfg(target_os = "linux")]
fn open_entry_file(parent: &Dir, name: &str) -> Result<cap_std::fs::File, std::io::Error> {
    use std::os::{fd::AsRawFd as _, unix::fs::OpenOptionsExt as _};
    if !is_single_component(name) {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "fixture entry names must be a single path component",
        ));
    }
    let path = format!("/proc/self/fd/{}/{name}", parent.as_raw_fd());
    let file = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(loader_open_flags::NOFOLLOW | loader_open_flags::NONBLOCK)
        .open(&path)?;
    Ok(cap_std::fs::File::from_std(file))
}

/// Return whether `name` is one ordinary path component.
#[cfg(target_os = "linux")]
fn is_single_component(name: &str) -> bool {
    !name.is_empty() && !name.contains('/') && name != "." && name != ".."
}

/// Open `name` beneath `parent` through a capability-relative open.
///
/// The no-follow and non-blocking flags are passed through `cap-std`; on
/// platforms whose resolver may follow a symlink despite those flags, the
/// inspection and post-open identity checks in the caller refuse the result.
#[cfg(not(target_os = "linux"))]
fn open_entry_file(parent: &Dir, name: &str) -> Result<cap_std::fs::File, std::io::Error> {
    parent
        .open_with(name, &entry_open_options())
        .map(|file| cap_std::fs::File::from_std(file.into_std()))
}

/// Open the directory entry `name` beneath `parent`, retaining its capability.
///
/// The name is inspected without following links before the open, the entry
/// is opened with the no-follow and non-blocking flags, and the opened
/// directory must match the inspection identity and the name's non-following
/// metadata after the open. On Linux the kernel's open is atomic; on a
/// resolver that can follow a symbolic link despite the flags, the inspection
/// identity refuses a followed link even if its target is moved into the
/// checked name. A name that is a symbolic link at inspection or at the
/// post-open check is reported as [`EntryOpenError::Symlink`]; the returned
/// capability must still be checked with [`verify_entry_name`] before its
/// contents are read.
pub(super) fn open_entry_candidate(parent: &Dir, name: &str) -> Result<Dir, EntryOpenError> {
    let inspected = require_inspected(parent, name, EntryKind::Directory)?;
    let file = open_entry_file(parent, name)
        .map_err(|error| classify_open_error(parent, name, error, false))?;
    let opened = Dir::from_std_file(file.into_std());
    let metadata = opened.dir_metadata().map_err(EntryOpenError::Io)?;
    require_same_as_inspected(&metadata, &inspected, EntryKind::Directory)?;
    require_same_entry(parent, name, &metadata)?;
    Ok(opened)
}

/// Read the non-following metadata of `name`, mapping absence to `Changed`.
fn current_entry_metadata(
    parent: &Dir,
    name: &str,
) -> Result<cap_std::fs::Metadata, EntryOpenError> {
    match parent.symlink_metadata(name) {
        Ok(metadata) => Ok(metadata),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Err(EntryOpenError::Changed),
        Err(error) => Err(EntryOpenError::Io(error)),
    }
}

/// Inspect `name` before opening it, refusing a symbolic link or wrong kind.
fn require_inspected(
    parent: &Dir,
    name: &str,
    kind: EntryKind,
) -> Result<cap_std::fs::Metadata, EntryOpenError> {
    let inspected = match parent.symlink_metadata(name) {
        Ok(inspected) => inspected,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Err(EntryOpenError::Missing(error));
        }
        Err(error) => return Err(EntryOpenError::Io(error)),
    };
    if inspected.file_type().is_symlink() {
        return Err(EntryOpenError::Symlink);
    }
    if !kind.accepts(&inspected) {
        return Err(kind.mismatch());
    }
    Ok(inspected)
}

/// Require `opened` to describe the same entry as the pre-open inspection.
///
/// A rename of the inspected entry updates its status-change time, so an
/// entry moved out of the name and back, or replaced by a new entry that
/// reuses the inode, has a different status-change time from the inspected
/// one and is refused. This narrows the identity-reuse window on platforms
/// whose resolver can still follow a link despite the open flags.
fn require_same_as_inspected(
    opened: &cap_std::fs::Metadata,
    inspected: &cap_std::fs::Metadata,
    kind: EntryKind,
) -> Result<(), EntryOpenError> {
    if !kind.accepts(opened) {
        return Err(kind.mismatch());
    }
    if !kind.same(opened, inspected) {
        return Err(EntryOpenError::Changed);
    }
    if !same_status_change(opened, inspected) {
        return Err(EntryOpenError::Changed);
    }
    Ok(())
}

/// Return whether `opened` and `inspected` have the same status-change time.
#[cfg(unix)]
fn same_status_change(opened: &cap_std::fs::Metadata, inspected: &cap_std::fs::Metadata) -> bool {
    use cap_std::fs::MetadataExt as _;
    opened.ctime() == inspected.ctime() && opened.ctime_nsec() == inspected.ctime_nsec()
}

/// Return whether `opened` and `inspected` have the same status-change time.
#[cfg(not(unix))]
fn same_status_change(_opened: &cap_std::fs::Metadata, _inspected: &cap_std::fs::Metadata) -> bool {
    true
}

/// The kind of entry a post-open identity check expects at a name.
#[derive(Clone, Copy)]
enum EntryKind {
    Directory,
    RegularFile,
}

impl EntryKind {
    /// Return the refusal reported when the entry has the wrong kind.
    const fn mismatch(self) -> EntryOpenError {
        match self {
            Self::Directory => EntryOpenError::NotDirectory,
            Self::RegularFile => EntryOpenError::NotRegularFile,
        }
    }

    /// Return whether `metadata` describes an entry of this kind.
    fn accepts(self, metadata: &cap_std::fs::Metadata) -> bool {
        match self {
            Self::Directory => metadata.is_dir(),
            Self::RegularFile => metadata.is_file(),
        }
    }

    /// Return whether `opened` and `current` describe the same entry.
    fn same(self, opened: &cap_std::fs::Metadata, current: &cap_std::fs::Metadata) -> bool {
        match self {
            Self::Directory => same_directory(opened, current),
            Self::RegularFile => same_file(opened, current),
        }
    }
}

/// Require the entry at `name` to be a non-symlink directory matching `opened`.
fn require_same_entry(
    parent: &Dir,
    name: &str,
    opened: &cap_std::fs::Metadata,
) -> Result<(), EntryOpenError> {
    require_matching_entry(parent, name, opened, EntryKind::Directory)
}

/// Require the entry at `name` to be a regular file matching `opened`.
fn require_same_file(
    parent: &Dir,
    name: &str,
    opened: &cap_std::fs::Metadata,
) -> Result<(), EntryOpenError> {
    require_matching_entry(parent, name, opened, EntryKind::RegularFile)
}

/// Require `name` to be a non-symlink entry of `kind` whose identity matches `opened`.
fn require_matching_entry(
    parent: &Dir,
    name: &str,
    opened: &cap_std::fs::Metadata,
    kind: EntryKind,
) -> Result<(), EntryOpenError> {
    if !kind.accepts(opened) {
        return Err(kind.mismatch());
    }
    let current = current_entry_metadata(parent, name)?;
    if current.file_type().is_symlink() {
        return Err(EntryOpenError::Symlink);
    }
    if !kind.accepts(&current) {
        return Err(kind.mismatch());
    }
    if !kind.same(opened, &current) {
        return Err(EntryOpenError::Changed);
    }
    Ok(())
}

/// Classify an open failure by the name's current non-following metadata.
fn classify_open_error(
    parent: &Dir,
    name: &str,
    error: std::io::Error,
    expect_file: bool,
) -> EntryOpenError {
    if error.kind() == std::io::ErrorKind::NotFound {
        return EntryOpenError::Missing(error);
    }
    match parent.symlink_metadata(name) {
        Ok(metadata) if metadata.file_type().is_symlink() => EntryOpenError::Symlink,
        Ok(metadata) if metadata.is_dir() => EntryOpenError::NotDirectory,
        Ok(metadata) if metadata.is_file() && expect_file => EntryOpenError::Io(error),
        Ok(_) => EntryOpenError::NotRegularFile,
        Err(_) => EntryOpenError::Io(error),
    }
}

/// Open and read a regular file entry without following a symbolic link.
///
/// The name is inspected before the open, the open is non-blocking and on
/// Linux is the kernel's atomic no-follow open, and the opened handle's
/// metadata must report a regular file matching the inspection identity and
/// the name's non-following metadata. A FIFO or device named like a fixture
/// file is refused without blocking, and a symbolic link followed by a
/// fallback resolver is refused by the pre-open identity even if its target is
/// moved into the checked name afterwards.
pub(super) fn read_regular_file(parent: &Dir, name: &str) -> Result<Vec<u8>, EntryOpenError> {
    use std::io::Read as _;
    let inspected = require_inspected(parent, name, EntryKind::RegularFile)?;
    let mut file = open_entry_file(parent, name)
        .map_err(|error| classify_open_error(parent, name, error, true))?;
    let metadata = file.metadata().map_err(EntryOpenError::Io)?;
    require_same_as_inspected(&metadata, &inspected, EntryKind::RegularFile)?;
    require_same_file(parent, name, &metadata)?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).map_err(EntryOpenError::Io)?;
    Ok(bytes)
}

/// Return whether `opened` and `current` describe the same regular file.
#[cfg(unix)]
fn same_file(opened: &cap_std::fs::Metadata, current: &cap_std::fs::Metadata) -> bool {
    use cap_std::fs::MetadataExt as _;
    current.is_file() && opened.dev() == current.dev() && opened.ino() == current.ino()
}

/// Return whether `opened` and `current` describe the same regular file.
#[cfg(not(unix))]
fn same_file(opened: &cap_std::fs::Metadata, current: &cap_std::fs::Metadata) -> bool {
    opened.is_file() && current.is_file() && opened.len() == current.len()
}

/// Verify that `name` beneath `parent` still names `opened`.
///
/// The opened capability holds its directory's identity, so this comparison
/// cannot be satisfied by a replacement that reuses an inode, and a name
/// swapped to a symbolic link is refused even if the link points inside
/// `parent`.
pub(super) fn verify_entry_name(
    parent: &Dir,
    name: &str,
    opened: &Dir,
) -> Result<(), EntryOpenError> {
    let opened_metadata = opened.dir_metadata().map_err(EntryOpenError::Io)?;
    require_same_entry(parent, name, &opened_metadata)
}

/// Open `name` beneath `parent` and verify the name still refers to it.
pub(super) fn open_entry_directory(parent: &Dir, name: &str) -> Result<Dir, EntryOpenError> {
    let opened = open_entry_candidate(parent, name)?;
    verify_entry_name(parent, name, &opened)?;
    Ok(opened)
}

/// Map an entry refusal to the fixture loader's diagnostic error.
pub(super) fn fixture_entry_error(path: &Utf8Path, refusal: EntryOpenError) -> HarnessError {
    match refusal {
        EntryOpenError::Missing(io_error) | EntryOpenError::Io(io_error) => {
            HarnessError::read(path, io_error)
        }
        EntryOpenError::Symlink => HarnessError::Inconsistent {
            fixture: String::from(path.as_str()),
            detail: format!("`{path}` is a symbolic link, which fixtures refuse"),
        },
        EntryOpenError::NotDirectory => HarnessError::Inconsistent {
            fixture: String::from(path.as_str()),
            detail: format!("`{path}` is not a directory"),
        },
        EntryOpenError::NotRegularFile => HarnessError::Inconsistent {
            fixture: String::from(path.as_str()),
            detail: format!("`{path}` is not a regular file"),
        },
        EntryOpenError::Changed => HarnessError::Inconsistent {
            fixture: String::from(path.as_str()),
            detail: format!("`{path}` changed while it was being opened"),
        },
    }
}

/// Return whether `before` and `after` describe the same directory.
#[cfg(unix)]
pub(super) fn same_directory(
    before: &cap_std::fs::Metadata,
    after: &cap_std::fs::Metadata,
) -> bool {
    use cap_std::fs::MetadataExt as _;
    after.is_dir() && before.dev() == after.dev() && before.ino() == after.ino()
}

/// Return whether `before` and `after` describe the same directory.
#[cfg(not(unix))]
pub(super) fn same_directory(
    before: &cap_std::fs::Metadata,
    after: &cap_std::fs::Metadata,
) -> bool {
    before.is_dir() && after.is_dir()
}

#[cfg(test)]
#[path = "loader_entry_tests.rs"]
mod tests;
