//! Cargo-binstall metadata constants and template expansion helpers.
//!
//! This module defines the expected cargo-binstall metadata values for the
//! `whitaker-installer` crate, as specified in the design document
//! (§ Installer release artefacts). The constants serve as a single source
//! of truth for both unit tests and BDD scenarios.

use crate::{
    artefact::target::TargetTriple,
    release_binary::ReleaseBinary,
    release_version::ReleaseVersion,
};

/// The GitHub repository URL prefix used in the `pkg-url` template.
pub const REPO_URL: &str = "https://github.com/leynos/whitaker";

/// The expected `pkg-url` template from `[package.metadata.binstall]`.
///
/// The extension is literal. cargo-binstall expands `{archive-format}` for
/// `pkg-fmt = "tgz"` to `tar.gz`, but the release publishes `.tgz`, so the
/// placeholder made binstall request a file that does not exist.
pub const PKG_URL_TEMPLATE: &str = concat!(
    "https://github.com/leynos/whitaker/releases/download/",
    "v{version}/{name}-{target}-v{version}.tgz"
);

/// The expected Windows `pkg-url` override: the same asset as a `.zip`.
pub const WINDOWS_PKG_URL_TEMPLATE: &str = concat!(
    "https://github.com/leynos/whitaker/releases/download/",
    "v{version}/{name}-{target}-v{version}.zip"
);

/// The expected `bin-dir` template from `[package.metadata.binstall]`.
pub const BIN_DIR_TEMPLATE: &str = "{name}-{target}-v{version}/{bin}{binary-ext}";

/// The default `pkg-fmt` value.
pub const DEFAULT_PKG_FMT: &str = "tgz";

/// The `pkg-fmt` override for Windows targets.
pub const WINDOWS_PKG_FMT: &str = "zip";

/// The Windows target triple that receives the `pkg-fmt` override.
pub const WINDOWS_OVERRIDE_TARGET: &str = "x86_64-pc-windows-msvc";

/// Values required to render one cargo-binstall release entry.
#[derive(Debug, Clone, Copy)]
pub struct BinstallRelease<'a> {
    /// Crate name used in the archive and binary paths.
    pub package_name: &'a str,
    /// Published crate version.
    pub version: &'a str,
    /// Rust compilation target triple.
    pub target: &'a str,
}

/// Build the binstall release record for one release executable.
///
/// This adapter owns the translation from the release identity and validated
/// inputs into the template fields, keeping `ReleaseBinary` free of metadata
/// concerns.
///
/// # Examples
///
/// ```
/// use whitaker_installer::{
///     artefact::target::TargetTriple,
///     binstall_metadata::release_for,
///     release_binary::ReleaseBinary,
///     release_version::ReleaseVersion,
/// };
///
/// let version = ReleaseVersion::try_from("0.4.0").expect("valid version");
/// let target = TargetTriple::try_from("x86_64-unknown-linux-gnu").expect("valid target");
/// let release = release_for(ReleaseBinary::Whitaker, &version, &target);
/// assert_eq!(
///     release.package_name, "whitaker",
///     "package name comes from the binary"
/// );
/// assert_eq!(
///     release.version, "0.4.0",
///     "version is borrowed from the validated input"
/// );
/// ```
#[must_use]
pub fn release_for<'a>(
    binary: ReleaseBinary,
    version: &'a ReleaseVersion,
    target: &'a TargetTriple,
) -> BinstallRelease<'a> {
    BinstallRelease {
        package_name: binary.package_name(),
        version: version.as_str(),
        target: target.as_str(),
    }
}

/// Expand the `pkg-url` template for a given version and target.
///
/// Replaces `{name}`, `{version}`, and `{target}` with the supplied values.
/// The template carries its extension literally: `.tgz` for all targets
/// except `x86_64-pc-windows-msvc`, whose override ends in `.zip`.
///
/// # Examples
///
/// ```
/// use whitaker_installer::binstall_metadata::expand_pkg_url;
///
/// let url = expand_pkg_url("0.2.0", "x86_64-unknown-linux-gnu");
/// assert!(url.ends_with(".tgz"));
/// ```
#[must_use]
pub fn expand_pkg_url(version: &str, target: &str) -> String {
    // Delegating through the installer's identity keeps the two-argument forms
    // and the enum from drifting apart: a rename of the installer's package
    // name updates both in one place.
    expand_pkg_url_for(BinstallRelease {
        package_name: ReleaseBinary::WhitakerInstaller.package_name(),
        version,
        target,
    })
}

/// Expand the `pkg-url` template for a release.
///
/// The archive format follows the same target override as
/// [`expand_pkg_url`].
///
/// # Examples
///
/// ```
/// use whitaker_installer::binstall_metadata::{BinstallRelease, expand_pkg_url_for};
///
/// let release = BinstallRelease {
///     package_name: "whitaker",
///     version: "0.2.7",
///     target: "x86_64-unknown-linux-gnu",
/// };
/// let url = expand_pkg_url_for(release);
/// assert!(url.contains("/whitaker-x86_64-unknown-linux-gnu-v0.2.7.tgz"));
/// ```
#[must_use]
pub fn expand_pkg_url_for(release: BinstallRelease<'_>) -> String {
    render_release(release, &BinstallTemplate::PackageUrl)
}

/// Expand the `bin-dir` template for a given version and target.
///
/// Replaces `{name}`, `{version}`, `{target}`, `{bin}`, and `{binary-ext}`
/// with the supplied values. `{bin}` is the binary name without a suffix, as
/// cargo-binstall defines it; `{binary-ext}` is `.exe` for Windows targets and
/// empty otherwise. Omitting `{binary-ext}` makes binstall look for
/// `whitaker-installer` inside a Windows archive that holds
/// `whitaker-installer.exe` (#592).
///
/// # Examples
///
/// ```
/// use whitaker_installer::binstall_metadata::expand_bin_dir;
///
/// let dir = expand_bin_dir("0.2.0", "x86_64-unknown-linux-gnu");
/// assert!(dir.ends_with("/whitaker-installer"));
/// ```
#[must_use]
pub fn expand_bin_dir(version: &str, target: &str) -> String {
    // Mirrors `expand_pkg_url`: the two-argument form names the installer.
    expand_bin_dir_for(BinstallRelease {
        package_name: ReleaseBinary::WhitakerInstaller.package_name(),
        version,
        target,
    })
}

/// Expand the `bin-dir` template for a release.
///
/// The binary name is the package name, with `.exe` appended for Windows.
///
/// # Examples
///
/// ```
/// use whitaker_installer::binstall_metadata::{BinstallRelease, expand_bin_dir_for};
///
/// let release = BinstallRelease {
///     package_name: "whitaker",
///     version: "0.2.7",
///     target: "x86_64-unknown-linux-gnu",
/// };
/// let dir = expand_bin_dir_for(release);
/// assert_eq!(dir, "whitaker-x86_64-unknown-linux-gnu-v0.2.7/whitaker");
/// ```
#[must_use]
pub fn expand_bin_dir_for(release: BinstallRelease<'_>) -> String {
    render_release(release, &BinstallTemplate::BinDirectory)
}

/// The cargo-binstall template a release field is rendered from.
enum BinstallTemplate {
    /// The `pkg-url` template, whose archive format depends on the target.
    PackageUrl,
    /// The `bin-dir` template, whose binary name depends on the target.
    BinDirectory,
}

/// Render one cargo-binstall template for `release`.
///
/// The archive format and binary name are the only target-sensitive fields:
/// the Windows override target downloads a `.zip` containing `whitaker.exe`,
/// while every other target downloads a `.tgz` containing `whitaker`.
fn render_release(release: BinstallRelease<'_>, template: &BinstallTemplate) -> String {
    let template_text = match template {
        BinstallTemplate::PackageUrl => package_url_template(release),
        BinstallTemplate::BinDirectory => BIN_DIR_TEMPLATE,
    };
    let rendered = template_text
        .replace("{name}", release.package_name)
        .replace("{version}", release.version)
        .replace("{target}", release.target);
    match template {
        BinstallTemplate::PackageUrl => rendered,
        BinstallTemplate::BinDirectory => rendered
            .replace("{bin}", release.package_name)
            .replace("{binary-ext}", binary_extension(release)),
    }
}

/// Return the `pkg-url` template cargo-binstall selects for `release`.
fn package_url_template(release: BinstallRelease<'_>) -> &'static str {
    if is_windows_release(release) {
        WINDOWS_PKG_URL_TEMPLATE
    } else {
        PKG_URL_TEMPLATE
    }
}

/// Return the executable suffix the release's binary carries.
fn binary_extension(release: BinstallRelease<'_>) -> &'static str {
    if is_windows_release(release) {
        ".exe"
    } else {
        ""
    }
}

/// Report whether `release` targets Windows, which is the only override.
///
/// Both target-sensitive fields ask the same question, and the helpers take the
/// whole release rather than its target so the file keeps no bare-string
/// arguments for `CodeScene`'s string-heavy-argument rule to flag.
fn is_windows_release(release: BinstallRelease<'_>) -> bool {
    release.target == WINDOWS_OVERRIDE_TARGET
}

// ---------------------------------------------------------------------------
// Test helpers (available to unit tests and integration tests via
// the `test-support` feature)
// ---------------------------------------------------------------------------

/// Load and parse the installer's `Cargo.toml`.
///
/// Returns the full TOML table for `installer/Cargo.toml`, located via
/// `CARGO_MANIFEST_DIR`. This helper is shared by unit tests and
/// behaviour-driven scenarios to avoid duplicating manifest-loading logic.
///
/// # Errors
///
/// Returns a description of the failure if the manifest cannot be read
/// or does not parse as TOML.
#[cfg(any(test, feature = "test-support"))]
pub fn load_cargo_toml() -> Result<toml::Table, String> {
    let manifest_dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    load_cargo_toml_from(&manifest_dir.join("Cargo.toml"))
}

/// Load and parse a Cargo manifest from an explicit path.
///
/// This variant lets package-level integration tests inspect another workspace
/// member's manifest while keeping the installer-facing `load_cargo_toml`
/// helper compatible for existing installer tests.
///
/// # Examples
///
/// ```
/// use std::path::Path;
///
/// use whitaker_installer::binstall_metadata::load_cargo_toml_from;
///
/// let manifest = load_cargo_toml_from(Path::new("Cargo.toml"))?;
/// assert!(manifest.contains_key("package"));
/// # Ok::<(), String>(())
/// ```
///
/// # Errors
///
/// Returns a description of the failure if the manifest cannot be read or
/// does not parse as TOML.
#[cfg(any(test, feature = "test-support"))]
pub fn load_cargo_toml_from(manifest_path: &std::path::Path) -> Result<toml::Table, String> {
    let content = std::fs::read_to_string(manifest_path)
        .map_err(|err| format!("failed to read {}: {err}", manifest_path.display()))?;
    content
        .parse::<toml::Table>()
        .map_err(|err| format!("failed to parse {} as TOML: {err}", manifest_path.display()))
}

/// Extract the `[package.metadata.binstall]` sub-table from a parsed
/// `Cargo.toml`.
///
/// # Errors
///
/// Returns a description of the failure if the expected table path is
/// missing.
#[cfg(any(test, feature = "test-support"))]
pub fn extract_binstall_table(table: &toml::Table) -> Result<toml::Table, String> {
    table
        .get("package")
        .and_then(|p| p.get("metadata"))
        .and_then(|m| m.get("binstall"))
        .and_then(|b| b.as_table())
        .cloned()
        .ok_or_else(|| "[package.metadata.binstall] table not found".to_owned())
}

#[cfg(test)]
#[path = "binstall_metadata_tests.rs"]
mod tests;
