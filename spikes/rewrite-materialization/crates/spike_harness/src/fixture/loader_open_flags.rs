//! Platform open flags for fixture entry opening.
//!
//! On Unix the loader opens through a kernel pathname (`/proc/self/fd` on
//! Linux, `/.vol` on macOS) with `std::fs::OpenOptions` and passes the
//! platform's `O_NOFOLLOW` and `O_NONBLOCK` flags as custom flags; `cap-std`
//! 4.0.3 does not expose its no-follow option publicly and its manual resolver
//! follows a final symbolic link on macOS. On Windows the flags pass through
//! `cap_std::fs::OpenOptionsExt::custom_flags`.

/// Refuse to follow a symbolic link in the final path component.
///
/// The selected value is the standard constant for the Unix families named in
/// the branches; an unlisted Unix target falls through to the Linux value and
/// would need its constant checked when that target is added.
#[cfg(unix)]
pub(crate) const NOFOLLOW: i32 = if cfg!(any(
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
///
/// The selected value is the standard constant for the Unix families named in
/// the branches; an unlisted Unix target falls through to the Linux value.
#[cfg(unix)]
pub(crate) const NONBLOCK: i32 = if cfg!(any(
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

/// Open a reparse point itself rather than its target (Windows).
#[cfg(windows)]
pub(crate) const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;

/// Allow a handle to a directory to be opened (Windows).
#[cfg(windows)]
pub(crate) const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;

/// Permit other opens to read, write, and delete the entry (Windows).
#[cfg(windows)]
pub(crate) const FILE_SHARE_READ_WRITE_DELETE: u32 = 0x0000_0007;
