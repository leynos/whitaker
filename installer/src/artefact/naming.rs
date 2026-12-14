//! Artefact naming policy for prebuilt lint library archives.
//!
//! Constructs deterministic archive names in the format specified by ADR-001:
//! `whitaker-lints-<git_sha>-<toolchain>-<target>.tar.zst`.

use std::fmt;

use super::{git_sha::GitSha, target::TargetTriple, toolchain_channel::ToolchainChannel};

/// The fixed prefix for all artefact archive names.
const ARTEFACT_PREFIX: &str = "whitaker-lints";

/// The fixed file extension for artefact archives.
const ARTEFACT_EXTENSION: &str = ".tar.zst";

/// Name the per-target manifest for one toolchain generation.
///
/// This is the name current installers request:
/// `manifest-<toolchain>-<target>.json`. It carries the toolchain so an
/// installer built for one generation can never be handed another
/// generation's manifest by a rolling release that has since moved on.
///
/// # Examples
///
/// ```
/// use whitaker_installer::artefact::{
///     naming::manifest_filename,
///     target::TargetTriple,
///     toolchain_channel::ToolchainChannel,
/// };
///
/// let toolchain: ToolchainChannel = "nightly-2026-05-28".try_into().expect("valid");
/// let target: TargetTriple = "x86_64-unknown-linux-gnu".try_into().expect("valid");
/// assert_eq!(
///     manifest_filename(&toolchain, &target),
///     "manifest-nightly-2026-05-28-x86_64-unknown-linux-gnu.json"
/// );
/// ```
#[must_use]
pub fn manifest_filename(toolchain: &ToolchainChannel, target: &TargetTriple) -> String {
    format!("manifest-{toolchain}-{target}.json")
}

/// Name the legacy per-target manifest, `manifest-<target>.json`.
///
/// Installers up to and including 0.3.0 request this name and take their
/// toolchain from the clone of the default branch. The rolling release keeps
/// publishing it, with the same bytes as the current generation's
/// [`manifest_filename`], so those installers keep working until every caller
/// has moved to an installer that names its own toolchain.
///
/// # Examples
///
/// ```
/// use whitaker_installer::artefact::{naming::legacy_manifest_filename, target::TargetTriple};
///
/// let target: TargetTriple = "x86_64-unknown-linux-gnu".try_into().expect("valid");
/// assert_eq!(
///     legacy_manifest_filename(&target),
///     "manifest-x86_64-unknown-linux-gnu.json"
/// );
/// ```
#[must_use]
pub fn legacy_manifest_filename(target: &TargetTriple) -> String {
    format!("manifest-{target}.json")
}

/// A fully-qualified artefact archive name.
///
/// Constructed from a git SHA, toolchain channel, and target triple, this
/// type produces the deterministic filename defined in ADR-001.
///
/// # Examples
///
/// ```
/// use whitaker_installer::artefact::{
///     git_sha::GitSha,
///     naming::ArtefactName,
///     target::TargetTriple,
///     toolchain_channel::ToolchainChannel,
/// };
///
/// let sha: GitSha = "abc1234".try_into().expect("valid git SHA");
/// let toolchain: ToolchainChannel = "nightly-2026-05-28"
///     .try_into()
///     .expect("valid toolchain channel");
/// let target: TargetTriple = "x86_64-unknown-linux-gnu"
///     .try_into()
///     .expect("valid target triple");
///
/// let name = ArtefactName::new(sha, toolchain, target);
/// assert_eq!(
///     name.to_string(),
///     "whitaker-lints-abc1234-nightly-2026-05-28-x86_64-unknown-linux-gnu.tar.zst"
/// );
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtefactName {
    git_sha: GitSha,
    toolchain: ToolchainChannel,
    target: TargetTriple,
}

impl ArtefactName {
    /// Create an artefact name from validated components.
    #[must_use]
    pub const fn new(git_sha: GitSha, toolchain: ToolchainChannel, target: TargetTriple) -> Self {
        Self {
            git_sha,
            toolchain,
            target,
        }
    }

    /// Return the git SHA component.
    #[must_use]
    pub const fn git_sha(&self) -> &GitSha { &self.git_sha }

    /// Return the toolchain channel component.
    #[must_use]
    pub const fn toolchain(&self) -> &ToolchainChannel { &self.toolchain }

    /// Return the target triple component.
    #[must_use]
    pub const fn target(&self) -> &TargetTriple { &self.target }

    /// Return the filename as a string without consuming the value.
    #[must_use]
    pub fn filename(&self) -> String { self.to_string() }
}

impl fmt::Display for ArtefactName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{ARTEFACT_PREFIX}-{}-{}-{}{}",
            self.git_sha, self.toolchain, self.target, ARTEFACT_EXTENSION
        )
    }
}

#[cfg(test)]
mod tests {
    //! Tests for artefact release-asset naming.

    use rstest::{fixture, rstest};

    use super::*;
    use crate::artefact::error::ArtefactError;

    #[fixture]
    fn sample_name() -> Result<ArtefactName, ArtefactError> {
        Ok(ArtefactName::new(
            GitSha::try_from("abc1234")?,
            ToolchainChannel::try_from("nightly-2026-05-28")?,
            TargetTriple::try_from("x86_64-unknown-linux-gnu")?,
        ))
    }

    #[rstest]
    fn display_matches_adr_format(sample_name: Result<ArtefactName, ArtefactError>) {
        let name = sample_name.expect("sample artefact name should build");

        assert_eq!(
            name.to_string(),
            concat!(
                "whitaker-lints-abc1234-nightly-2026-05-28",
                "-x86_64-unknown-linux-gnu.tar.zst"
            )
        );
    }

    #[rstest]
    fn filename_matches_display(sample_name: Result<ArtefactName, ArtefactError>) {
        let name = sample_name.expect("sample artefact name should build");

        assert_eq!(name.filename(), name.to_string());
    }

    #[rstest]
    fn accessors_return_components(sample_name: Result<ArtefactName, ArtefactError>) {
        let name = sample_name.expect("sample artefact name should build");

        assert_eq!(name.git_sha().as_str(), "abc1234");
        assert_eq!(name.toolchain().as_str(), "nightly-2026-05-28");
        assert_eq!(name.target().as_str(), "x86_64-unknown-linux-gnu");
    }

    /// Map the toolchain-named and the legacy manifests to their filenames.
    #[rstest]
    fn manifest_names_carry_the_toolchain_and_the_legacy_name_does_not() {
        let toolchain = ToolchainChannel::try_from("nightly-2026-05-28").expect("valid");
        let target = TargetTriple::try_from("aarch64-apple-darwin").expect("valid");

        assert_eq!(
            manifest_filename(&toolchain, &target),
            "manifest-nightly-2026-05-28-aarch64-apple-darwin.json",
            "the current name must carry the toolchain before the target"
        );
        assert_eq!(
            legacy_manifest_filename(&target),
            "manifest-aarch64-apple-darwin.json",
            "the legacy name must carry the target alone"
        );
    }

    #[rstest]
    fn different_targets_produce_different_names() {
        let sha = GitSha::try_from("abc1234").expect("valid");
        let ch = ToolchainChannel::try_from("nightly-2026-05-28").expect("valid");

        let linux = ArtefactName::new(
            sha.clone(),
            ch.clone(),
            TargetTriple::try_from("x86_64-unknown-linux-gnu").expect("valid"),
        );
        let macos = ArtefactName::new(
            sha,
            ch,
            TargetTriple::try_from("aarch64-apple-darwin").expect("valid"),
        );

        assert_ne!(linux.to_string(), macos.to_string());
    }
}
