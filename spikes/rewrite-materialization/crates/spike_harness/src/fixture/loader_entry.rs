//! Capability-relative directory entry opening with name verification.
//!
//! The loader opens a side root or a `sources` target through the kernel's
//! atomic no-follow open, relative to the retained parent capability, and
//! requires the opened handle to be the kind of entry expected and the name
//! to still refer to that opened handle after the open. Because the open is
//! atomic, a symbolic link at the name is refused by the kernel rather than
//! followed by a resolver, and because the opened handle is held while the
//! name is checked, a replacement after the open cannot re-use its inode.

use camino::Utf8Path;
use cap_std::fs_utf8::Dir;

use crate::spike_error::HarnessError;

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

/// Open `name` beneath `parent` through the kernel's atomic no-follow open.
///
/// Linux exposes open descriptors through procfs at `/proc/self/fd`, where the
/// kernel resolves a child name below the retained directory descriptor
/// without following a symbolic link in that name. `O_NOFOLLOW | O_NONBLOCK`
/// makes the kernel refuse a symbolic link and avoid blocking on a FIFO. On
/// other Unix systems a descriptor path is not traversable, so the
/// capability-relative open with the same flags is used.
#[cfg(target_os = "linux")]
fn open_entry_file(parent: &Dir, name: &str) -> Result<cap_std::fs::File, std::io::Error> {
    use std::os::{fd::AsRawFd as _, unix::fs::OpenOptionsExt as _};
    if !is_single_component(name) {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "fixture entry names must be a single path component",
        ));
    }
    require_fd_directory("/proc/self/fd")?;
    let path = format!("/proc/self/fd/{}/{name}", parent.as_raw_fd());
    let file = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(
            crate::fixture::loader_open_flags::NOFOLLOW
                | crate::fixture::loader_open_flags::NONBLOCK,
        )
        .open(&path)?;
    Ok(cap_std::fs::File::from_std(file))
}

/// Require the Linux procfs descriptor directory to be present.
#[cfg(target_os = "linux")]
fn require_fd_directory(fd_dir: &str) -> Result<(), std::io::Error> {
    std::fs::metadata(fd_dir).map_err(|_| {
        std::io::Error::new(
            std::io::ErrorKind::NotFound,
            format!("opening fixture entries requires the `{fd_dir}` directory"),
        )
    })?;
    Ok(())
}

/// Return whether `name` is one ordinary path component.
#[cfg(target_os = "linux")]
fn is_single_component(name: &str) -> bool {
    !name.is_empty() && !name.contains('/') && name != "." && name != ".."
}

/// Open `name` beneath `parent` through the no-follow open on other Unix.
#[cfg(all(unix, not(target_os = "linux")))]
fn open_entry_file(parent: &Dir, name: &str) -> Result<cap_std::fs::File, std::io::Error> {
    open_capability_entry(parent, name)
}

/// Open `name` beneath `parent` through the capability-relative open with the
/// no-follow and non-blocking flags where the platform supports them.
#[cfg(any(all(unix, not(target_os = "linux")), not(any(unix, windows))))]
fn open_capability_entry(parent: &Dir, name: &str) -> Result<cap_std::fs::File, std::io::Error> {
    let mut options = cap_std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use cap_std::fs::OpenOptionsExt as _;
        options.custom_flags(
            crate::fixture::loader_open_flags::NOFOLLOW
                | crate::fixture::loader_open_flags::NONBLOCK,
        );
    }
    parent
        .open_with(name, &options)
        .map(|file| cap_std::fs::File::from_std(file.into_std()))
}

/// Open `name` beneath `parent` through a capability-relative open on Windows.
///
/// `FILE_FLAG_OPEN_REPARSE_POINT` opens a symbolic link itself rather than its
/// target, and the caller refuses a handle whose metadata reports a symbolic
/// link, so the link is never followed.
#[cfg(windows)]
fn open_entry_file(parent: &Dir, name: &str) -> Result<cap_std::fs::File, std::io::Error> {
    use cap_std::fs::OpenOptionsExt as _;
    let mut options = cap_std::fs::OpenOptions::new();
    options.read(true);
    options.custom_flags(0x0020_0000);
    parent
        .open_with(name, &options)
        .map(|file| cap_std::fs::File::from_std(file.into_std()))
}

/// Open `name` beneath `parent` through a capability-relative open elsewhere.
#[cfg(not(any(unix, windows)))]
fn open_entry_file(parent: &Dir, name: &str) -> Result<cap_std::fs::File, std::io::Error> {
    open_capability_entry(parent, name)
}

/// Open the directory entry `name` beneath `parent`, retaining its capability.
///
/// The entry is opened with the kernel's atomic no-follow open and the opened
/// handle is required to be a directory, not a symbolic link, and to match the
/// name's non-following metadata after the open. A symbolic link at the name
/// is refused as [`EntryOpenError::Symlink`], and a name changed after the
/// open is refused as [`EntryOpenError::Changed`]. The returned capability
/// must still be checked with [`verify_entry_name`] before its contents are
/// read.
pub(super) fn open_entry_candidate(parent: &Dir, name: &str) -> Result<Dir, EntryOpenError> {
    let file = open_entry_file(parent, name)
        .map_err(|error| classify_open_error(parent, name, error, false))?;
    let metadata = file.metadata().map_err(EntryOpenError::Io)?;
    if metadata.file_type().is_symlink() {
        return Err(EntryOpenError::Symlink);
    }
    if !metadata.is_dir() {
        return Err(EntryOpenError::NotDirectory);
    }
    let opened = Dir::from_std_file(file.into_std());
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
/// The open is the kernel's atomic no-follow open, non-blocking on Unix, and
/// the opened handle must report a regular file that is not a symbolic link
/// and matches the name's non-following metadata after the open. A FIFO or
/// device named like a fixture file is refused without blocking, and a
/// symbolic link at the name is refused by the open rather than followed.
pub(super) fn read_regular_file(parent: &Dir, name: &str) -> Result<Vec<u8>, EntryOpenError> {
    use std::io::Read as _;
    let mut file = open_entry_file(parent, name)
        .map_err(|error| classify_open_error(parent, name, error, true))?;
    let metadata = file.metadata().map_err(EntryOpenError::Io)?;
    if metadata.file_type().is_symlink() {
        return Err(EntryOpenError::Symlink);
    }
    if !metadata.is_file() {
        return Err(EntryOpenError::NotRegularFile);
    }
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
