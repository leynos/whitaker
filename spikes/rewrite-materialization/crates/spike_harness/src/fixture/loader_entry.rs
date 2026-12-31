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
/// The open uses the no-follow and non-blocking flags, and the opened
/// directory is then required to match the name's non-following metadata.
/// Because `cap-primitives` can fall back to a manual resolver that follows a
/// symlink even when `O_NOFOLLOW` is set, the identity check compares the
/// opened handle with the name's entry without following it: a resolver that
/// followed a symbolic link reports a different identity and is refused. A
/// name that is a symbolic link at that check is reported as
/// [`EntryOpenError::Symlink`]; the returned capability must still be checked
/// with [`verify_entry_name`] before its contents are read.
pub(super) fn open_entry_candidate(parent: &Dir, name: &str) -> Result<Dir, EntryOpenError> {
    let file = parent
        .open_with(name, &entry_open_options())
        .map_err(|error| classify_open_error(parent, name, error, false))?;
    let opened = Dir::from_std_file(file.into_std());
    let metadata = opened.dir_metadata().map_err(EntryOpenError::Io)?;
    if !metadata.is_dir() {
        return Err(EntryOpenError::NotDirectory);
    }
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
/// The open is non-blocking and the opened handle's metadata must report a
/// regular file, and it must match the name's non-following metadata, so a
/// FIFO or device named like a fixture file is refused without blocking and a
/// symbolic link followed by a fallback resolver is refused by the comparison.
pub(super) fn read_regular_file(parent: &Dir, name: &str) -> Result<Vec<u8>, EntryOpenError> {
    use std::io::Read as _;
    let mut file = parent
        .open_with(name, &entry_open_options())
        .map_err(|error| classify_open_error(parent, name, error, true))?;
    let metadata = file.metadata().map_err(EntryOpenError::Io)?;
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
