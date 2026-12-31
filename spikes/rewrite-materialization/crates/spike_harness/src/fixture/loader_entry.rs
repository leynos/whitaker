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

/// OS open flags that make an entry open atomic and non-blocking.
///
/// `cap-std` 4.0.3 does not expose its no-follow option, so the loader passes
/// the platform's `O_NOFOLLOW` and `O_NONBLOCK` flags through
/// `OpenOptionsExt::custom_flags`. The selected values are the standard
/// constants for the Unix families named in each branch; an unlisted Unix
/// target falls through to the Linux values and would need its constants
/// checked when that target is added.
#[cfg(unix)]
mod open_flags {
    /// Refuse to follow a symbolic link in the final path component.
    pub(super) const NOFOLLOW: i32 = if cfg!(any(
        target_os = "macos",
        target_os = "ios",
        target_os = "tvos",
        target_os = "watchos",
        target_os = "freebsd",
        target_os = "netbsd",
        target_os = "openbsd",
        target_os = "dragonfly",
    )) {
        0x0100
    } else if cfg!(any(
        target_arch = "aarch64",
        target_arch = "arm",
        target_arch = "powerpc",
        target_arch = "powerpc64"
    )) {
        0x8000
    } else {
        0x20000
    };

    /// Return immediately instead of blocking on a FIFO or device.
    pub(super) const NONBLOCK: i32 = if cfg!(any(
        target_os = "macos",
        target_os = "ios",
        target_os = "tvos",
        target_os = "watchos",
        target_os = "freebsd",
        target_os = "netbsd",
        target_os = "openbsd",
        target_os = "dragonfly"
    )) {
        0x0004
    } else if cfg!(any(
        target_arch = "mips",
        target_arch = "mips64",
        target_arch = "mips32r6",
        target_arch = "mips64r6"
    )) {
        0x0080
    } else if cfg!(any(target_arch = "sparc", target_arch = "sparc64")) {
        0x4000
    } else {
        0x0800
    };
}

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
fn entry_open_options() -> cap_std::fs::OpenOptions {
    let mut options = cap_std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use cap_std::fs::OpenOptionsExt as _;
        options.custom_flags(open_flags::NOFOLLOW | open_flags::NONBLOCK);
    }
    options
}

/// Open the directory entry `name` beneath `parent`, retaining its capability.
///
/// The open is the only inspection of the entry: no metadata is inspected
/// before the open, and the open itself refuses to follow a symbolic link, so
/// a transient symlink at the name cannot be traversed. A name that is a
/// symbolic link is reported as [`EntryOpenError::Symlink`]; the returned
/// capability must still be checked with [`verify_entry_name`] before its
/// contents are read.
pub(super) fn open_entry_candidate(parent: &Dir, name: &str) -> Result<Dir, EntryOpenError> {
    match parent.open_with(name, &entry_open_options()) {
        Ok(file) => {
            let opened = Dir::from_std_file(file.into_std());
            let metadata = opened.dir_metadata().map_err(EntryOpenError::Io)?;
            if metadata.is_dir() {
                Ok(opened)
            } else {
                Err(EntryOpenError::NotDirectory)
            }
        }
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

/// Open and read a regular file entry without following a symbolic link.
///
/// The open is non-blocking and the opened handle's metadata must report a
/// regular file, so a FIFO or device named like a fixture file is refused
/// without blocking and a symbolic link is refused by the open itself.
pub(super) fn read_regular_file(parent: &Dir, name: &str) -> Result<Vec<u8>, EntryOpenError> {
    use std::io::Read as _;
    let mut file = parent
        .open_with(name, &entry_open_options())
        .map_err(|error| match error.kind() {
            std::io::ErrorKind::NotFound => EntryOpenError::Missing(error),
            _ => match parent.symlink_metadata(name) {
                Ok(metadata) if metadata.file_type().is_symlink() => EntryOpenError::Symlink,
                Ok(metadata) if metadata.is_file() => EntryOpenError::Io(error),
                Ok(_) => EntryOpenError::NotRegularFile,
                Err(_) => EntryOpenError::Io(error),
            },
        })?;
    let metadata = file.metadata().map_err(EntryOpenError::Io)?;
    if !metadata.is_file() {
        return Err(EntryOpenError::NotRegularFile);
    }
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).map_err(EntryOpenError::Io)?;
    Ok(bytes)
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
