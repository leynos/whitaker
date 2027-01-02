//! Kernel no-follow opening of single fixture-entry names.
//!
//! The fixture loader supports Linux, macOS, and Windows through one
//! capability-based path: the retained parent opens the single-component entry
//! name with [`cap_std::fs::OpenOptions`], which `cap-fs-ext` extends with
//! the follow and non-blocking controls. Asking for
//! [`cap_fs_ext::FollowSymlinks::No`] makes the kernel refuse a symbolic link
//! in the final component, and asking for non-blocking prevents a FIFO or
//! device from wedging the open.
//!
//! `cap-std` issues the open relative to the retained parent's directory
//! descriptor (`openat` or `openat2` on Unix, `CreateFile` through the
//! directory handle on Windows), so replacing the parent's path after it was
//! retained cannot redirect the open to another directory. On Windows the open
//! stops at a reparse point so the caller can refuse it from metadata without
//! following it.
//!
//! Any other target returns an `Unsupported` error so that
//! [`super::loader_entry`] never classifies it as a missing entry.

use cap_std::fs_utf8::Dir;

/// Open a reparse point itself rather than its target (Windows).
#[cfg(windows)]
const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;

/// Allow a handle to a directory to be opened (Windows).
#[cfg(windows)]
const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;

/// Permit other opens to read, write, and delete the entry (Windows).
#[cfg(windows)]
const FILE_SHARE_READ_WRITE_DELETE: u32 = 0x0000_0007;

/// One validated ordinary path component.
///
/// Carrying the checked component rather than a bare string keeps the
/// single-component rule at the boundary and names the strings that flow
/// through the platform opens.
#[derive(Clone, Copy, Debug)]
pub(super) struct EntryName<'a>(&'a str);

impl<'a> EntryName<'a> {
    /// Validate `name` as one ordinary path component.
    ///
    /// # Errors
    ///
    /// Returns [`std::io::ErrorKind::InvalidInput`] for an empty name, a dot
    /// component, or a name containing a path separator or NUL byte.
    pub(super) fn new(name: &'a str) -> Result<Self, std::io::Error> {
        let is_component =
            !name.is_empty() && name != "." && name != ".." && !name.contains(['/', '\\', '\0']);
        if is_component {
            Ok(Self(name))
        } else {
            Err(invalid_entry_name())
        }
    }

    /// Return the validated component text.
    pub(super) const fn as_str(self) -> &'a str { self.0 }
}

/// Build the refusal for a name that is not one path component.
fn invalid_entry_name() -> std::io::Error {
    std::io::Error::new(
        std::io::ErrorKind::InvalidInput,
        "fixture entry names must be a single path component",
    )
}

/// Open `name` beneath `parent` without following a symbolic link.
///
/// # Errors
///
/// Returns [`std::io::ErrorKind::InvalidInput`] for a name that is not one
/// path component, [`std::io::ErrorKind::Unsupported`] on a target other than
/// Linux, macOS, or Windows, and the platform open error otherwise.
pub(super) fn open_entry_file(
    parent: &Dir,
    name: &str,
) -> Result<cap_std::fs::File, std::io::Error> {
    let entry = EntryName::new(name)?;
    open_platform_entry(parent, entry)
}

/// Build the options for a no-follow, non-blocking open of one entry.
#[cfg(any(target_os = "linux", target_os = "macos", windows))]
fn entry_open_options() -> cap_std::fs::OpenOptions {
    use cap_fs_ext::{FollowSymlinks, OpenOptionsFollowExt as _, OpenOptionsSyncExt as _};
    let mut options = cap_std::fs::OpenOptions::new();
    options.read(true);
    options.follow(FollowSymlinks::No);
    options.nonblock(true);
    #[cfg(windows)]
    configure_windows_options(&mut options);
    options
}

/// Retain Windows handles to directories and replaceable entries.
#[cfg(windows)]
fn configure_windows_options(options: &mut cap_std::fs::OpenOptions) {
    use cap_std::fs::OpenOptionsExt as _;
    options.share_mode(FILE_SHARE_READ_WRITE_DELETE);
    options.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS);
}

/// Open `entry` relative to the retained `parent` directory.
#[cfg(any(target_os = "linux", target_os = "macos", windows))]
fn open_platform_entry(
    parent: &Dir,
    entry: EntryName<'_>,
) -> Result<cap_std::fs::File, std::io::Error> {
    let options = entry_open_options();
    parent.as_cap_std().open_with(entry.as_str(), &options)
}

/// Refuse targets other than the supported platforms.
#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
fn open_platform_entry(
    _parent: &Dir,
    _entry: EntryName<'_>,
) -> Result<cap_std::fs::File, std::io::Error> {
    Err(std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        "opening fixture entries is supported only on Linux, macOS, and Windows",
    ))
}

#[cfg(test)]
#[path = "loader_entry_open_tests.rs"]
mod tests;
