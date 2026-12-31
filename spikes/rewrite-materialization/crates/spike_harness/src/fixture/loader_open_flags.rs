//! Unix open flags for capability-relative entry opening.
//!
//! `cap-std` 4.0.3 does not expose its no-follow option, so the loader passes
//! the platform's `O_NOFOLLOW` and `O_NONBLOCK` flags through
//! `OpenOptionsExt::custom_flags` where a capability-relative open is used, and
//! through `std::fs::OpenOptions` on the Linux kernel-open path.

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
