//! The executables the release workflow packages for `cargo-binstall`.
//!
//! Two Whitaker executables are distributed as release archives: the legacy
//! `whitaker-installer` and the root `whitaker` command. Their archive names,
//! inner directory names, and binary names all derive from the package's
//! name, but each also has an independent Cargo feature set and build command
//! (`REQ-INSTALLER-UNCHANGED`). Keeping the set closed in one enum lets the
//! packaging library, the packager binary, and the binstall metadata adapter
//! share a single identity, and lets a typo fail at argument-parse time rather
//! than producing a mislabelled archive.
//!
//! # Examples
//!
//! ```
//! use whitaker_installer::release_binary::ReleaseBinary;
//!
//! assert_eq!(
//!     ReleaseBinary::Whitaker.package_name(),
//!     "whitaker",
//!     "the root CLI package name is whitaker"
//! );
//! assert_eq!(
//!     ReleaseBinary::WhitakerInstaller.package_name(),
//!     "whitaker-installer",
//!     "the installer package name is whitaker-installer"
//! );
//! ```

/// An executable that the release workflow packages for `cargo-binstall`.
///
/// The variant names match the crates.io package names, so the packager CLI's
/// `--package whitaker` and `--package whitaker-installer` values map to them
/// without a second spelling.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ReleaseBinary {
    /// The root `whitaker` command-line interface.
    Whitaker,
    /// The legacy `whitaker-installer` executable.
    WhitakerInstaller,
}

impl ReleaseBinary {
    /// Every release executable, in release order.
    ///
    /// The installer is listed first because it is the longer-standing
    /// executable and its archive has always shipped; the root CLI follows.
    pub const ALL: [Self; 2] = [Self::WhitakerInstaller, Self::Whitaker];

    /// Return the crates.io package name, which is also the archive's leading
    /// segment.
    ///
    /// # Examples
    ///
    /// ```
    /// use whitaker_installer::release_binary::ReleaseBinary;
    ///
    /// assert_eq!(
    ///     ReleaseBinary::Whitaker.package_name(),
    ///     "whitaker",
    ///     "the root CLI package name is whitaker"
    /// );
    /// ```
    #[must_use]
    pub const fn package_name(self) -> &'static str {
        match self {
            Self::Whitaker => "whitaker",
            Self::WhitakerInstaller => "whitaker-installer",
        }
    }

    /// Return the Cargo binary target name, which is also the member name
    /// inside the archive (without the platform's executable suffix).
    ///
    /// # Examples
    ///
    /// ```
    /// use whitaker_installer::release_binary::ReleaseBinary;
    ///
    /// assert_eq!(
    ///     ReleaseBinary::WhitakerInstaller.bin_name(),
    ///     "whitaker-installer",
    ///     "the installer binary name is whitaker-installer"
    /// );
    /// ```
    #[must_use]
    pub const fn bin_name(self) -> &'static str {
        match self {
            Self::Whitaker => "whitaker",
            Self::WhitakerInstaller => "whitaker-installer",
        }
    }
}

#[cfg(test)]
mod tests {
    //! Tests for the release executable identity.

    use super::*;

    /// Check both executable names match their Cargo package and binary names.
    #[test]
    fn package_and_bin_names_are_whitaker_and_whitaker_installer() {
        assert_eq!(
            ReleaseBinary::Whitaker.package_name(),
            "whitaker",
            "the root CLI's package name is whitaker"
        );
        assert_eq!(
            ReleaseBinary::Whitaker.bin_name(),
            "whitaker",
            "the root CLI's binary name is whitaker"
        );
        assert_eq!(
            ReleaseBinary::WhitakerInstaller.package_name(),
            "whitaker-installer",
            "the installer's package name is whitaker-installer"
        );
        assert_eq!(
            ReleaseBinary::WhitakerInstaller.bin_name(),
            "whitaker-installer",
            "the installer's binary name is whitaker-installer"
        );
    }

    /// Check `ALL` names both executables exactly once.
    #[test]
    fn all_covers_every_variant_exactly_once() {
        assert_eq!(ReleaseBinary::ALL.len(), 2, "publish both executables");
        assert!(
            ReleaseBinary::ALL.contains(&ReleaseBinary::Whitaker),
            "ALL must include the root CLI"
        );
        assert!(
            ReleaseBinary::ALL.contains(&ReleaseBinary::WhitakerInstaller),
            "ALL must include the installer"
        );
    }
}
