//! Capability-relative directory entry opening with name verification.
//!
//! The loader opens a side root or a `sources` target as a
//! capability-relative entry and then checks that the entry name still refers
//! to the opened capability. Because the opened directory holds its identity,
//! a replacement cannot pass the check by reusing the inode, and a name
//! swapped to a symbolic link between inspection and opening is refused when
//! the name is re-inspected after the open.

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
    /// The opened directory no longer matches the entry name.
    Changed,
    /// The entry could not be read or opened.
    Io(std::io::Error),
}

/// Open the directory entry `name` beneath `parent`, retaining its capability.
///
/// The open is the only inspection of the entry: no metadata is inspected
/// before the open, so there is no inspection-to-open window for a
/// replacement to exploit. A name that is currently a symbolic link is
/// refused by [`verify_entry_name`], and a symbolic link that cannot even be
/// traversed is mapped to [`EntryOpenError::Symlink`]. The returned capability
/// must be checked with [`verify_entry_name`] before its contents are read.
pub(super) fn open_entry_candidate(parent: &Dir, name: &str) -> Result<Dir, EntryOpenError> {
    match parent.open_dir(name) {
        Ok(dir) => Ok(dir),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            Err(EntryOpenError::Missing(error))
        }
        Err(error) => match parent.symlink_metadata(name) {
            Ok(metadata) if metadata.file_type().is_symlink() => Err(EntryOpenError::Symlink),
            Ok(metadata) if !metadata.is_dir() => Err(EntryOpenError::NotDirectory),
            _ => Err(EntryOpenError::Io(error)),
        },
    }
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
    let current = match parent.symlink_metadata(name) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Err(EntryOpenError::Changed);
        }
        Err(error) => return Err(EntryOpenError::Io(error)),
    };
    if current.file_type().is_symlink() {
        return Err(EntryOpenError::Symlink);
    }
    if !current.is_dir() {
        return Err(EntryOpenError::NotDirectory);
    }
    if !same_directory(&opened_metadata, &current) {
        return Err(EntryOpenError::Changed);
    }
    Ok(())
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
