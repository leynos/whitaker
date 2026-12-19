//! Release-binary archive packaging for `cargo-binstall`.
//!
//! Creates `.tgz` (gzip-compressed tar) or `.zip` archives for either Whitaker
//! release executable — `whitaker-installer` or the root `whitaker` command —
//! following the naming and layout the crate's `[package.metadata.binstall]`
//! table defines (`INV-NAME`, `INV-MEMBER`).
//!
//! # Archive layout
//!
//! Each archive contains a single top-level directory named
//! `<package>-<target>-v<version>/` with the binary inside:
//!
//! ```text
//! whitaker-x86_64-unknown-linux-gnu-v0.4.0/
//!   whitaker
//! ```
//!
//! Windows archives use `.zip` format and the `.exe` suffix.
//!
//! The release workflow and the Makefile reach this module only through the
//! `whitaker-package-installer` binary, so its public items are a library
//! surface for tests and for the packager binary, not for end users.

use std::{
    fs,
    io,
    path::{Path, PathBuf},
};

use thiserror::Error;

pub use crate::{artefact::target::TargetTriple, version::Version};
use crate::{
    binstall_metadata::{DEFAULT_PKG_FMT, WINDOWS_PKG_FMT},
    release_binary::ReleaseBinary,
    release_version::ReleaseVersion,
};

/// Supported archive formats for release packaging.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArchiveFormat {
    /// Gzip-compressed tar archive (`.tgz`).
    Tgz,
    /// ZIP archive (`.zip`).
    Zip,
}

/// Parameters for packaging one release executable into an archive.
#[derive(Debug)]
pub struct ReleasePackageParams {
    /// Which executable to package.
    pub binary: ReleaseBinary,
    /// The crate version, validated so it cannot escape the output directory.
    pub version: ReleaseVersion,
    /// The target triple (e.g. `"x86_64-unknown-linux-gnu"`).
    pub target: TargetTriple,
    /// Path to the compiled executable.
    pub binary_path: PathBuf,
    /// Directory where the output archive will be written.
    pub output_dir: PathBuf,
}

/// Output produced by [`package_release_binary`].
#[derive(Debug)]
pub struct ReleasePackageOutput {
    /// Path to the created archive file.
    pub archive_path: PathBuf,
    /// The archive filename (e.g.
    /// `"whitaker-x86_64-unknown-linux-gnu-v0.4.0.tgz"`).
    pub archive_name: String,
}

/// Errors that can occur during release packaging.
///
/// `#[non_exhaustive]` so a later variant (for example, a new archive format)
/// can arrive without another source-breaking change to a 0.x consumer.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum ReleasePackagingError {
    /// An I/O error during archive creation.
    #[error("I/O error during packaging: {0}")]
    Io(#[from] std::io::Error),
    /// The binary file to be packaged was not found.
    #[error("binary file not found: {0}")]
    BinaryNotFound(PathBuf),
    /// A ZIP archive error.
    #[error("ZIP archive error: {0}")]
    Zip(#[from] zip::result::ZipError),
}

/// Compute the archive filename for a binary, version, and target.
///
/// Returns a filename matching the binstall `pkg-url` template:
/// `<package>-<target>-v<version>.tgz` (or `.zip` for Windows).
///
/// # Examples
///
/// ```
/// use whitaker_installer::{
///     artefact::target::TargetTriple,
///     release_binary::ReleaseBinary,
///     release_packaging::archive_filename,
///     release_version::ReleaseVersion,
/// };
///
/// let version = ReleaseVersion::try_from("0.4.0").expect("valid version");
/// let target = TargetTriple::try_from("x86_64-unknown-linux-gnu").expect("valid target");
/// assert_eq!(
///     archive_filename(ReleaseBinary::Whitaker, &version, &target),
///     "whitaker-x86_64-unknown-linux-gnu-v0.4.0.tgz"
/// );
/// ```
#[must_use]
pub fn archive_filename(
    binary: ReleaseBinary,
    version: &ReleaseVersion,
    target: &TargetTriple,
) -> String {
    let ext = if target.is_windows() {
        WINDOWS_PKG_FMT
    } else {
        DEFAULT_PKG_FMT
    };
    format!(
        "{}-{}-v{}.{ext}",
        binary.package_name(),
        target.as_str(),
        version.as_str()
    )
}

/// Compute the inner directory name for a binary, version, and target.
///
/// Returns the top-level directory name within the archive:
/// `<package>-<target>-v<version>`.
///
/// # Examples
///
/// ```
/// use whitaker_installer::{
///     artefact::target::TargetTriple,
///     release_binary::ReleaseBinary,
///     release_packaging::inner_dir_name,
///     release_version::ReleaseVersion,
/// };
///
/// let version = ReleaseVersion::try_from("0.4.0").expect("valid version");
/// let target = TargetTriple::try_from("aarch64-apple-darwin").expect("valid target");
/// assert_eq!(
///     inner_dir_name(ReleaseBinary::Whitaker, &version, &target),
///     "whitaker-aarch64-apple-darwin-v0.4.0"
/// );
/// ```
#[must_use]
pub fn inner_dir_name(
    binary: ReleaseBinary,
    version: &ReleaseVersion,
    target: &TargetTriple,
) -> String {
    format!(
        "{}-{}-v{}",
        binary.package_name(),
        target.as_str(),
        version.as_str()
    )
}

/// Compute the binary filename for a binary and target.
///
/// Returns `<bin>.exe` for Windows targets and `<bin>` for all others.
///
/// # Examples
///
/// ```
/// use whitaker_installer::{
///     artefact::target::TargetTriple,
///     release_binary::ReleaseBinary,
///     release_packaging::binary_filename,
/// };
///
/// let windows = TargetTriple::try_from("x86_64-pc-windows-msvc").expect("valid");
/// assert_eq!(
///     binary_filename(ReleaseBinary::Whitaker, &windows),
///     "whitaker.exe"
/// );
/// ```
#[must_use]
pub fn binary_filename(binary: ReleaseBinary, target: &TargetTriple) -> String {
    if target.is_windows() {
        format!("{}.exe", binary.bin_name())
    } else {
        binary.bin_name().to_owned()
    }
}

/// Determine the archive format for a given target.
///
/// Returns [`ArchiveFormat::Zip`] for `x86_64-pc-windows-msvc` and
/// [`ArchiveFormat::Tgz`] for all other targets.
///
/// # Examples
///
/// ```
/// use whitaker_installer::{
///     artefact::target::TargetTriple,
///     release_packaging::{ArchiveFormat, archive_format},
/// };
///
/// let windows = TargetTriple::try_from("x86_64-pc-windows-msvc").expect("valid");
/// assert_eq!(archive_format(&windows), ArchiveFormat::Zip);
/// ```
#[must_use]
pub fn archive_format(target: &TargetTriple) -> ArchiveFormat {
    if target.is_windows() {
        ArchiveFormat::Zip
    } else {
        ArchiveFormat::Tgz
    }
}

/// Package a release executable into the appropriate archive format.
///
/// Creates a `.tgz` or `.zip` archive (depending on the target) in the output
/// directory, with the binary nested inside a top-level directory matching the
/// binstall `bin-dir` template.
///
/// # Errors
///
/// Returns [`ReleasePackagingError::BinaryNotFound`] if the binary does not
/// exist, or [`ReleasePackagingError::Io`] / [`ReleasePackagingError::Zip`] on
/// archive creation failures.
pub fn package_release_binary(
    params: &ReleasePackageParams,
) -> Result<ReleasePackageOutput, ReleasePackagingError> {
    if !params.binary_path.is_file() {
        return Err(ReleasePackagingError::BinaryNotFound(
            params.binary_path.clone(),
        ));
    }

    fs::create_dir_all(&params.output_dir)?;

    let name = archive_filename(params.binary, &params.version, &params.target);
    let output_path = params.output_dir.join(&name);
    let inner_dir = inner_dir_name(params.binary, &params.version, &params.target);
    let bin_name = binary_filename(params.binary, &params.target);

    match archive_format(&params.target) {
        ArchiveFormat::Tgz => {
            create_tgz_archive(&output_path, &inner_dir, &params.binary_path, &bin_name)?;
        }
        ArchiveFormat::Zip => {
            create_zip_archive(&output_path, &inner_dir, &params.binary_path, &bin_name)?;
        }
    }

    Ok(ReleasePackageOutput {
        archive_path: output_path,
        archive_name: name,
    })
}

/// Create a `.tgz` archive containing the binary inside a directory.
fn create_tgz_archive(
    output_path: &Path,
    inner_dir: &str,
    binary_path: &Path,
    bin_name: &str,
) -> Result<(), ReleasePackagingError> {
    let output_file = fs::File::create(output_path)?;
    let gz_encoder = flate2::write::GzEncoder::new(output_file, flate2::Compression::default());
    let mut archive = tar::Builder::new(gz_encoder);
    // cargo-binstall skips every entry that is not a regular file or a
    // directory, and a linked binary often has holes; see
    // `archive_entry_type_tests`.
    archive.sparse(false);

    let archive_entry_path = format!("{inner_dir}/{bin_name}");
    archive.append_path_with_name(binary_path, &archive_entry_path)?;
    let finished_encoder = archive.into_inner()?;
    finished_encoder.finish()?;

    Ok(())
}

/// Create a `.zip` archive containing the binary inside a directory.
fn create_zip_archive(
    output_path: &Path,
    inner_dir: &str,
    binary_path: &Path,
    bin_name: &str,
) -> Result<(), ReleasePackagingError> {
    let output_file = fs::File::create(output_path)?;
    let mut zip_writer = zip::ZipWriter::new(output_file);

    let archive_entry_path = format!("{inner_dir}/{bin_name}");
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    zip_writer.start_file(&archive_entry_path, options)?;

    let mut binary_file = fs::File::open(binary_path)?;
    io::copy(&mut binary_file, &mut zip_writer)?;

    zip_writer.finish()?;
    Ok(())
}

#[cfg(test)]
#[path = "release_packaging_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "release_packaging_snapshot_tests.rs"]
mod snapshot_tests;
