//! Directory entry opening with name verification.
//!
//! The loader opens a side root or a `sources` target through the kernel's
//! atomic no-follow open described in [`super::loader_entry_open`], then
//! requires the opened handle to be the kind of entry expected and the name
//! to still refer to that opened handle after the open. Because the open is
//! atomic, a symbolic link at the name is refused by the kernel rather than
//! followed by a resolver, and because the opened handle is held while the
//! name is checked, a replacement after the open cannot re-use its inode.

use camino::Utf8Path;
use cap_std::fs_utf8::Dir;

use crate::{
    fixture::{loader_entry_open::open_entry_file, loader_identity::EntryIdentity},
    spike_error::HarnessError,
};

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

/// Open the directory entry `name` beneath `parent`, retaining its capability.
///
/// The entry is opened with the kernel's atomic no-follow open and the opened
/// handle is required to be a directory, not a symbolic link, and to match the
/// name's non-following metadata after the open. A symbolic link at the name
/// is refused as [`EntryOpenError::Symlink`], and a name changed after the
/// open is refused as [`EntryOpenError::Changed`]. The returned capability
/// must still be checked with [`verify_entry_name`] before its contents are
/// read.
#[cfg(test)]
pub(super) fn open_entry_candidate(parent: &Dir, name: &str) -> Result<Dir, EntryOpenError> {
    open_entry_candidate_with(parent, name, || {}, || {})
}

/// Open `name` beneath `parent`, running `before_open` before the kernel open
/// and `after_open` immediately after a successful open.
///
/// The opened handle is required to be an ordinary entry of `kind` that is not
/// a symbolic link. Production callers pass no-op hooks; tests use the hooks to
/// interleave a transient symbolic link with the kernel open deterministically.
fn open_checked_entry<Before, After>(
    parent: &Dir,
    name: &str,
    kind: EntryKind,
    (before_open, after_open): (Before, After),
) -> Result<(cap_std::fs::File, cap_std::fs::Metadata), EntryOpenError>
where
    Before: FnOnce(),
    After: FnOnce(),
{
    before_open();
    let file = open_entry_file(parent, name)
        .map_err(|error| classify_open_error(parent, name, error, kind.is_file()))?;
    after_open();
    let metadata = file.metadata().map_err(EntryOpenError::Io)?;
    if metadata.file_type().is_symlink() {
        return Err(EntryOpenError::Symlink);
    }
    if !kind.accepts(&metadata) {
        return Err(kind.mismatch());
    }
    Ok((file, metadata))
}

/// Open `name` beneath `parent`, retaining its verified capability.
fn open_entry_candidate_with<Before, After>(
    parent: &Dir,
    name: &str,
    before_open: Before,
    after_open: After,
) -> Result<Dir, EntryOpenError>
where
    Before: FnOnce(),
    After: FnOnce(),
{
    let (file, metadata) = open_checked_entry(
        parent,
        name,
        EntryKind::Directory,
        (before_open, after_open),
    )?;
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

    /// Return whether this kind expects a regular file rather than a directory.
    const fn is_file(self) -> bool { matches!(self, Self::RegularFile) }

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
    match error.kind() {
        std::io::ErrorKind::NotFound => return EntryOpenError::Missing(error),
        std::io::ErrorKind::Unsupported | std::io::ErrorKind::InvalidInput => {
            return EntryOpenError::Io(error);
        }
        _ => {}
    }
    let Ok(metadata) = parent.symlink_metadata(name) else {
        return EntryOpenError::Io(error);
    };
    if metadata.file_type().is_symlink() {
        return EntryOpenError::Symlink;
    }
    if expect_file {
        if metadata.is_dir() {
            EntryOpenError::NotDirectory
        } else if metadata.is_file() {
            EntryOpenError::Io(error)
        } else {
            EntryOpenError::NotRegularFile
        }
    } else if metadata.is_dir() {
        EntryOpenError::Io(error)
    } else {
        EntryOpenError::NotDirectory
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
    read_regular_file_with(parent, name, || {}, || {})
}

/// Read `name` beneath `parent`, running the hooks around the kernel open.
fn read_regular_file_with<Before, After>(
    parent: &Dir,
    name: &str,
    before_open: Before,
    after_open: After,
) -> Result<Vec<u8>, EntryOpenError>
where
    Before: FnOnce(),
    After: FnOnce(),
{
    use std::io::Read as _;
    let (mut file, metadata) = open_checked_entry(
        parent,
        name,
        EntryKind::RegularFile,
        (before_open, after_open),
    )?;
    require_same_file(parent, name, &metadata)?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).map_err(EntryOpenError::Io)?;
    Ok(bytes)
}

/// Return whether `opened` and `current` describe the same regular file.
fn same_file(opened: &cap_std::fs::Metadata, current: &cap_std::fs::Metadata) -> bool {
    opened.is_file() && current.is_file() && EntryIdentity::same_cap(opened, current)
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
    open_entry_directory_with(parent, name, || {}, || {})
}

/// Open and verify `name` beneath `parent`, running the hooks around the open.
fn open_entry_directory_with<Before, After>(
    parent: &Dir,
    name: &str,
    before_open: Before,
    after_open: After,
) -> Result<Dir, EntryOpenError>
where
    Before: FnOnce(),
    After: FnOnce(),
{
    let opened = open_entry_candidate_with(parent, name, before_open, after_open)?;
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
fn same_directory(before: &cap_std::fs::Metadata, after: &cap_std::fs::Metadata) -> bool {
    before.is_dir() && after.is_dir() && EntryIdentity::same_cap(before, after)
}

#[cfg(test)]
#[path = "loader_entry_tests.rs"]
mod tests;
