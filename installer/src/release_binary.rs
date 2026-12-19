//! The executables the release workflow packages for `cargo-binstall`.
//!
//! Two Whitaker executables are distributed as release archives: the legacy
//! `whitaker-installer` and the root `whitaker` command. Their archive names,
//! inner directory names, and binary names all derive from the package's
//! name, but each also has an independent Cargo feature set and build command
//! (`REQ-INSTALLER-UNCHANGED`). Keeping the set closed in one enum lets the
//! packaging library, the packager binary, and the binstall metadata share a
//! single identity, and lets a typo fail at argument-parse time rather than
//! producing a mislabelled archive.
//!
//! # Examples
//!
//! ```
//! use whitaker_installer::release_binary::ReleaseBinary;
//!
//! assert_eq!(ReleaseBinary::Whitaker.package_name(), "whitaker");
//! assert_eq!(
//!     ReleaseBinary::WhitakerInstaller.package_name(),
//!     "whitaker-installer"
//! );
//! ```

use crate::{
    artefact::target::TargetTriple,
    binstall_metadata::BinstallRelease,
    release_version::ReleaseVersion,
};

/// An executable that the release workflow packages for `cargo-binstall`.
///
/// The variant names are the `clap` value names, so a command line says
/// `--package whitaker` or `--package whitaker-installer`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, clap::ValueEnum)]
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
    /// assert_eq!(ReleaseBinary::Whitaker.package_name(), "whitaker");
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
    ///     "whitaker-installer"
    /// );
    /// ```
    #[must_use]
    pub const fn bin_name(self) -> &'static str {
        match self {
            Self::Whitaker => "whitaker",
            Self::WhitakerInstaller => "whitaker-installer",
        }
    }

    /// Describe this executable's release for binstall template expansion.
    ///
    /// # Examples
    ///
    /// ```
    /// use whitaker_installer::{
    ///     artefact::target::TargetTriple,
    ///     release_binary::ReleaseBinary,
    ///     release_version::ReleaseVersion,
    /// };
    ///
    /// let version = ReleaseVersion::try_from("0.4.0").expect("valid version");
    /// let target = TargetTriple::try_from("x86_64-unknown-linux-gnu").expect("valid target");
    /// let release = ReleaseBinary::Whitaker.binstall_release(&version, &target);
    /// assert_eq!(release.package_name, "whitaker");
    /// assert_eq!(release.version, "0.4.0");
    /// ```
    #[must_use]
    pub fn binstall_release<'a>(
        self,
        version: &'a ReleaseVersion,
        target: &'a TargetTriple,
    ) -> BinstallRelease<'a> {
        BinstallRelease {
            package_name: self.package_name(),
            version: version.as_str(),
            target: target.as_str(),
        }
    }
}

#[cfg(test)]
mod tests {
    //! Tests for the release executable identity.

    use super::*;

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

    #[test]
    fn all_covers_every_variant_exactly_once() {
        assert_eq!(ReleaseBinary::ALL.len(), 2, "publish both executables");
        assert!(ReleaseBinary::ALL.contains(&ReleaseBinary::Whitaker));
        assert!(ReleaseBinary::ALL.contains(&ReleaseBinary::WhitakerInstaller));
    }

    /// Pin the `clap` value names so a `--package` value cannot drift from the
    /// package name a consumer types.
    #[test]
    fn clap_value_names_match_the_package_names() {
        use clap::ValueEnum as _;

        for binary in ReleaseBinary::ALL {
            assert_eq!(
                binary
                    .to_possible_value()
                    .expect("every variant is a value")
                    .get_name(),
                binary.package_name(),
                "the clap value name must equal the package name"
            );
        }
    }

    #[test]
    fn binstall_release_carries_the_identity_and_inputs() {
        let version = ReleaseVersion::try_from("0.4.0").expect("valid version");
        let target = TargetTriple::try_from("x86_64-unknown-linux-gnu").expect("valid target");
        let release = ReleaseBinary::Whitaker.binstall_release(&version, &target);
        assert_eq!(release.package_name, "whitaker");
        assert_eq!(release.version, "0.4.0");
        assert_eq!(release.target, "x86_64-unknown-linux-gnu");
    }
}
