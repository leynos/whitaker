//! Kernel no-follow opening of single fixture-entry names.
//!
//! The fixture loader supports Linux, macOS, and Windows. Each platform opens
//! the entry with the kernel refusing to follow a symbolic link in the final
//! component before the caller inspects the returned handle:
//!
//! - Linux opens `/proc/self/fd/<parent-fd>/<name>` with `O_NOFOLLOW | O_NONBLOCK`, so procfs
//!   resolves the retained descriptor and the kernel enforces no-follow on `name`. The procfs
//!   directory is a prerequisite.
//! - macOS opens `/.vol/<device>/<inode>/<name>` with `O_NOFOLLOW | O_NONBLOCK`. The kernel's volfs
//!   translates the alias to the retained directory by filesystem identity and then resolves `name`
//!   beneath it with the final-component no-follow flag. The alias is probed first because some
//!   volumes do not answer volfs lookups; an unavailable alias is reported as an `Unsupported`
//!   prerequisite error, never as a missing entry.
//! - Windows opens `name` with `FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS` and a
//!   share mode that permits deletion, obtaining a handle to the reparse point itself so the caller
//!   can refuse it from metadata without following it.
//! - Any other target returns an `Unsupported` error.
//!
//! Prerequisite failures use [`std::io::ErrorKind::Unsupported`] so that
//! [`super::loader_entry`] never classifies them as a missing entry.

use cap_std::fs_utf8::Dir;

#[cfg(target_os = "macos")]
use super::loader_identity::EntryIdentity;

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

/// A platform directory alias that resolves to the retained directory.
#[cfg(target_os = "macos")]
#[derive(Clone, Debug)]
pub(super) struct DirectoryAlias(String);

#[cfg(target_os = "macos")]
impl DirectoryAlias {
    /// Build the macOS volfs alias for the directory identified by `identity`.
    pub(super) fn volfs(identity: EntryIdentity) -> Option<Self> {
        identity.volfs_alias().map(Self)
    }

    /// Build an alias from literal text.
    #[cfg(all(test, target_os = "macos"))]
    pub(super) fn from_text(text: &str) -> Self { Self(String::from(text)) }

    /// Return the alias as a path prefix.
    pub(super) fn as_str(&self) -> &str { &self.0 }

    /// Build the path of `name` beneath this alias.
    pub(super) fn entry_path(&self, name: EntryName<'_>) -> String {
        format!("{}/{name}", self.0, name = name.as_str())
    }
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
/// path component, [`std::io::ErrorKind::Unsupported`] when the platform
/// prerequisite for atomic no-follow opening is unavailable, and the platform
/// open error otherwise.
pub(super) fn open_entry_file(
    parent: &Dir,
    name: &str,
) -> Result<cap_std::fs::File, std::io::Error> {
    let entry = EntryName::new(name)?;
    open_platform_entry(parent, entry)
}

/// Open `entry` beneath `parent` through Linux's procfs descriptor directory.
#[cfg(target_os = "linux")]
fn open_platform_entry(
    parent: &Dir,
    entry: EntryName<'_>,
) -> Result<cap_std::fs::File, std::io::Error> {
    use std::os::{fd::AsRawFd as _, unix::fs::OpenOptionsExt as _};
    require_fd_directory(fd_directory())?;
    let path = format!(
        "/proc/self/fd/{}/{name}",
        parent.as_raw_fd(),
        name = entry.as_str()
    );
    let file = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(
            crate::fixture::loader_open_flags::NOFOLLOW
                | crate::fixture::loader_open_flags::NONBLOCK,
        )
        .open(&path)?;
    Ok(cap_std::fs::File::from_std(file))
}

/// Return the Linux procfs descriptor directory.
#[cfg(target_os = "linux")]
const fn fd_directory() -> &'static str { "/proc/self/fd" }

/// Require the Linux procfs descriptor directory to be present.
#[cfg(target_os = "linux")]
pub(super) fn require_fd_directory(fd_dir: &str) -> Result<(), std::io::Error> {
    std::fs::metadata(fd_dir).map_err(|error| {
        std::io::Error::new(
            std::io::ErrorKind::Unsupported,
            format!("opening fixture entries requires the `{fd_dir}` directory: {error}"),
        )
    })?;
    Ok(())
}

/// Open `entry` beneath `parent` through macOS's volfs directory alias.
#[cfg(target_os = "macos")]
fn open_platform_entry(
    parent: &Dir,
    entry: EntryName<'_>,
) -> Result<cap_std::fs::File, std::io::Error> {
    use std::os::unix::fs::OpenOptionsExt as _;
    let alias = retained_alias(parent)?;
    let path = alias.entry_path(entry);
    let opened = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(
            crate::fixture::loader_open_flags::NOFOLLOW
                | crate::fixture::loader_open_flags::NONBLOCK,
        )
        .open(&path);
    match opened {
        Ok(file) => Ok(cap_std::fs::File::from_std(file)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            // Report a missing entry only while the alias still names the
            // retained parent; a volume that stopped answering volfs is a
            // prerequisite failure, not an absent entry.
            retained_alias(parent)?;
            Err(error)
        }
        Err(error) => Err(error),
    }
}

/// Resolve the macOS volfs alias for `parent` and confirm it names `parent`.
#[cfg(target_os = "macos")]
pub(super) fn retained_alias(parent: &Dir) -> Result<DirectoryAlias, std::io::Error> {
    let metadata = parent.dir_metadata()?;
    let identity = EntryIdentity::of_cap(&metadata);
    let alias = DirectoryAlias::volfs(identity).ok_or_else(|| {
        volfs_prerequisite_error(String::from(
            "opening fixture entries on macOS requires a Unix device and inode identity",
        ))
    })?;
    verify_volfs_alias(&alias, identity)?;
    Ok(alias)
}

/// Require `alias` to resolve to the directory identified by `identity`.
#[cfg(target_os = "macos")]
pub(super) fn verify_volfs_alias(
    alias: &DirectoryAlias,
    identity: EntryIdentity,
) -> Result<(), std::io::Error> {
    let resolved = std::fs::symlink_metadata(alias.as_str()).map_err(|error| {
        volfs_prerequisite_error(format!(
            "opening fixture entries on macOS requires the `{alias}` volfs alias: {error}",
            alias = alias.as_str(),
        ))
    })?;
    if identity.matches_std(&resolved) && resolved.is_dir() {
        Ok(())
    } else {
        Err(volfs_prerequisite_error(format!(
            "the `{alias}` volfs alias does not name the retained directory",
            alias = alias.as_str(),
        )))
    }
}

/// Build the macOS volfs prerequisite error.
#[cfg(target_os = "macos")]
fn volfs_prerequisite_error(detail: String) -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::Unsupported, detail)
}

/// Open `entry` beneath `parent` through a Windows open that stops at a reparse
/// point.
#[cfg(windows)]
fn open_platform_entry(
    parent: &Dir,
    entry: EntryName<'_>,
) -> Result<cap_std::fs::File, std::io::Error> {
    use cap_std::fs::OpenOptionsExt as _;
    let mut options = cap_std::fs::OpenOptions::new();
    options.read(true);
    options.share_mode(crate::fixture::loader_open_flags::FILE_SHARE_READ_WRITE_DELETE);
    options.custom_flags(
        crate::fixture::loader_open_flags::FILE_FLAG_OPEN_REPARSE_POINT
            | crate::fixture::loader_open_flags::FILE_FLAG_BACKUP_SEMANTICS,
    );
    parent
        .open_with(entry.as_str(), &options)
        .map(|file| cap_std::fs::File::from_std(file.into_std()))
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
