//! Unit tests for release-binary archive packaging.

use std::fs;

use rstest::rstest;

use super::*;
use crate::artefact::error::ArtefactError;

// ---------------------------------------------------------------------------
// Shared fixtures
// ---------------------------------------------------------------------------

/// Reports whether `name` has the required `.tgz` archive suffix.
///
/// Extensions are compared case-insensitively so a differently cased suffix
/// is still recognized as the same archive format.
fn has_tgz_suffix(name: &str) -> bool {
    std::path::Path::new(name)
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case(std::ffi::OsStr::new("tgz")))
}

/// A temporary directory with a fake binary suitable for packaging.
struct PackagingFixture {
    temp: tempfile::TempDir,
    binary_path: std::path::PathBuf,
}

/// Create a [`PackagingFixture`] for the given binary and target, writing a
/// fake binary with the provided content into a fresh temporary directory.
fn packaging_fixture(
    binary: ReleaseBinary,
    target: &str,
    content: &[u8],
) -> std::io::Result<PackagingFixture> {
    let temp = tempfile::tempdir()?;
    let triple = TargetTriple::try_from(target).map_err(std::io::Error::other)?;
    let binary_path = temp.path().join(binary_filename(binary, &triple));
    fs::write(&binary_path, content)?;
    Ok(PackagingFixture { temp, binary_path })
}

/// Build [`ReleasePackageParams`] for the installer from a fixture, version,
/// and target.
fn params_from_fixture(
    fixture: &PackagingFixture,
    version: &str,
    target: &str,
) -> std::result::Result<ReleasePackageParams, ArtefactError> {
    Ok(ReleasePackageParams {
        binary: ReleaseBinary::WhitakerInstaller,
        version: release_version(version),
        target: TargetTriple::try_from(target)?,
        binary_path: fixture.binary_path.clone(),
        output_dir: fixture.temp.path().to_path_buf(),
    })
}

/// Build a validated [`ReleaseVersion`] from a known-good test string.
fn release_version(version: &str) -> ReleaseVersion {
    ReleaseVersion::try_from(version).expect("the test version must be admissible")
}

/// Read entry paths from a `.tgz` archive, failing explicitly on errors.
fn read_tgz_entry_paths(archive_path: &std::path::Path) -> std::io::Result<Vec<String>> {
    let file = fs::File::open(archive_path)?;
    let gz = flate2::read::GzDecoder::new(file);
    let mut tar_archive = tar::Archive::new(gz);
    tar_archive
        .entries()?
        .map(|entry_result| {
            let entry = entry_result?;
            let path = entry.path()?;
            Ok(path.to_string_lossy().into_owned())
        })
        .collect()
}

/// Read entry names from a `.zip` archive, failing explicitly on errors.
fn read_zip_entry_names(
    archive_path: &std::path::Path,
) -> std::result::Result<Vec<String>, zip::result::ZipError> {
    let file = fs::File::open(archive_path)?;
    let zip_archive = zip::ZipArchive::new(file)?;
    (0..zip_archive.len())
        .map(|index| {
            zip_archive
                .name_for_index(index)
                .map(str::to_owned)
                .ok_or(zip::result::ZipError::FileNotFound)
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Pure function tests
// ---------------------------------------------------------------------------

#[rstest]
#[case::installer_tgz(ReleaseBinary::WhitakerInstaller, "x86_64-unknown-linux-gnu")]
#[case::installer_macos(ReleaseBinary::WhitakerInstaller, "aarch64-apple-darwin")]
#[case::cli_tgz(ReleaseBinary::Whitaker, "x86_64-unknown-linux-gnu")]
#[case::cli_macos(ReleaseBinary::Whitaker, "aarch64-apple-darwin")]
fn archive_filename_tgz_for_non_windows(#[case] binary: ReleaseBinary, #[case] target: &str) {
    let v = release_version("0.2.1");
    let t = TargetTriple::try_from(target).expect("valid target");
    let name = archive_filename(binary, &v, &t);
    let package = binary.package_name();
    assert!(has_tgz_suffix(&name), "expected .tgz suffix, got {name}");
    assert!(
        name.starts_with(&format!("{package}-")),
        "expected {package} in name, got {name}"
    );
    assert!(name.contains(target), "expected target in name, got {name}");
    assert!(
        name.contains("v0.2.1"),
        "expected version in name, got {name}"
    );
}

#[rstest]
#[case::installer(
    ReleaseBinary::WhitakerInstaller,
    "whitaker-installer-x86_64-pc-windows-msvc-v0.2.1.zip"
)]
#[case::cli(ReleaseBinary::Whitaker, "whitaker-x86_64-pc-windows-msvc-v0.2.1.zip")]
fn archive_filename_zip_for_windows(#[case] binary: ReleaseBinary, #[case] expected: &str) {
    let v = release_version("0.2.1");
    let t = TargetTriple::try_from("x86_64-pc-windows-msvc").expect("valid target");
    assert_eq!(archive_filename(binary, &v, &t), expected);
}

#[rstest]
#[case::linux(
    "x86_64-unknown-linux-gnu",
    "whitaker-installer-x86_64-unknown-linux-gnu-v0.2.1"
)]
#[case::macos(
    "aarch64-apple-darwin",
    "whitaker-installer-aarch64-apple-darwin-v0.2.1"
)]
#[case::windows(
    "x86_64-pc-windows-msvc",
    "whitaker-installer-x86_64-pc-windows-msvc-v0.2.1"
)]
fn inner_dir_name_matches_expected(#[case] target: &str, #[case] expected: &str) {
    assert_eq!(
        inner_dir_name(
            ReleaseBinary::WhitakerInstaller,
            &release_version("0.2.1"),
            &TargetTriple::try_from(target).expect("valid target")
        ),
        expected
    );
}

#[test]
fn inner_dir_name_uses_the_root_cli_package() {
    assert_eq!(
        inner_dir_name(
            ReleaseBinary::Whitaker,
            &release_version("0.4.0"),
            &TargetTriple::try_from("aarch64-apple-darwin").expect("valid target")
        ),
        "whitaker-aarch64-apple-darwin-v0.4.0"
    );
}

#[rstest]
#[case::linux("x86_64-unknown-linux-gnu")]
#[case::macos("aarch64-apple-darwin")]
fn binary_filename_unix(#[case] target: &str) {
    let triple = TargetTriple::try_from(target).expect("valid target");
    assert_eq!(
        binary_filename(ReleaseBinary::WhitakerInstaller, &triple),
        "whitaker-installer"
    );
    assert_eq!(
        binary_filename(ReleaseBinary::Whitaker, &triple),
        "whitaker"
    );
}

#[test]
fn binary_filename_windows() {
    let triple = TargetTriple::try_from("x86_64-pc-windows-msvc").expect("valid target");
    assert_eq!(
        binary_filename(ReleaseBinary::WhitakerInstaller, &triple),
        "whitaker-installer.exe"
    );
    assert_eq!(
        binary_filename(ReleaseBinary::Whitaker, &triple),
        "whitaker.exe"
    );
}

#[rstest]
#[case::linux_x86("x86_64-unknown-linux-gnu")]
#[case::linux_arm("aarch64-unknown-linux-gnu")]
#[case::macos_x86("x86_64-apple-darwin")]
#[case::macos_arm("aarch64-apple-darwin")]
fn archive_format_tgz_for_non_windows(#[case] target: &str) {
    assert_eq!(
        archive_format(&TargetTriple::try_from(target).expect("valid target")),
        ArchiveFormat::Tgz
    );
}

#[test]
fn archive_format_zip_for_windows() {
    assert_eq!(
        archive_format(&TargetTriple::try_from("x86_64-pc-windows-msvc").expect("valid target")),
        ArchiveFormat::Zip
    );
}

#[cfg(test)]
#[path = "release_packaging_archive_tests.rs"]
mod archive_tests;
