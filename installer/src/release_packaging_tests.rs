//! Unit tests for release-binary archive packaging.

use std::io;

use camino::{Utf8Path, Utf8PathBuf};
use cap_std::{ambient_authority, fs_utf8::Dir};
use rstest::rstest;

use super::*;

// ---------------------------------------------------------------------------
// Shared fixtures
// ---------------------------------------------------------------------------

/// Report whether the path has the required `.tgz` archive suffix.
///
/// Extensions are compared case-insensitively so a differently cased suffix
/// is still recognized as the same archive format.
fn has_tgz_suffix(name: &Utf8Path) -> bool {
    name.extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("tgz"))
}

/// A temporary directory with a fake binary suitable for packaging.
struct PackagingFixture {
    _temp: tempfile::TempDir,
    root: Utf8PathBuf,
    binary_path: Utf8PathBuf,
    target: TargetTriple,
}

/// Create a [`PackagingFixture`] for the given binary and target, writing a
/// fake binary with the provided content into a fresh temporary directory.
fn packaging_fixture(
    binary: ReleaseBinary,
    target: &str,
    content: &[u8],
) -> io::Result<PackagingFixture> {
    let temp = tempfile::tempdir()?;
    let root = Utf8PathBuf::try_from(temp.path().to_owned())
        .map_err(|_| io::Error::other("temporary directory path must be UTF-8"))?;
    let triple = TargetTriple::try_from(target).map_err(io::Error::other)?;
    let binary_name = binary_filename(binary, &triple);
    let binary_path = root.join(&binary_name);
    let dir = Dir::open_ambient_dir(&root, ambient_authority())?;
    dir.write(&binary_name, content)?;
    Ok(PackagingFixture {
        _temp: temp,
        root,
        binary_path,
        target: triple,
    })
}

/// Build [`ReleasePackageParams`] for `binary` from a fixture and version.
///
/// The target comes from the fixture so the staged binary and the package
/// params cannot disagree about the triple.
fn params_from_fixture(
    binary: ReleaseBinary,
    fixture: &PackagingFixture,
    version: &ReleaseVersion,
) -> ReleasePackageParams {
    ReleasePackageParams {
        binary,
        version: version.clone(),
        target: fixture.target.clone(),
        binary_path: fixture.binary_path.clone(),
        output_dir: fixture.root.clone(),
    }
}

/// Build a validated [`ReleaseVersion`] from a known-good test string.
fn release_version(version: &str) -> ReleaseVersion {
    ReleaseVersion::try_from(version).expect("the test version must be admissible")
}

/// Open a file through its parent directory capability.
fn open_archive(archive_path: &Utf8Path) -> io::Result<cap_std::fs_utf8::File> {
    let parent = archive_path
        .parent()
        .filter(|parent| !parent.as_str().is_empty())
        .unwrap_or_else(|| Utf8Path::new("."));
    let name = archive_path
        .file_name()
        .ok_or_else(|| io::Error::other("archive path must name a file"))?;
    Dir::open_ambient_dir(parent, ambient_authority())?.open(name)
}

/// Read entry paths from a `.tgz` archive, failing explicitly on errors.
fn read_tgz_entry_paths(archive_path: &Utf8Path) -> io::Result<Vec<String>> {
    let file = open_archive(archive_path)?;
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
    archive_path: &Utf8Path,
) -> std::result::Result<Vec<String>, zip::result::ZipError> {
    let file = open_archive(archive_path)?;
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

/// One binary and target for an archive-filename case.
#[derive(Clone, Copy)]
struct FilenameCase {
    binary: ReleaseBinary,
    target: &'static str,
}

/// One binary and the archive filename expected for it.
#[derive(Clone, Copy)]
struct ExpectedNameCase {
    binary: ReleaseBinary,
    expected: &'static str,
}

/// One target and the inner directory name expected for it.
#[derive(Clone, Copy)]
struct InnerDirCase {
    target: &'static str,
    expected: &'static str,
}

/// One target and the two binary names expected for it.
#[derive(Clone, Copy)]
struct BinaryNamesCase {
    target: &'static str,
    installer: &'static str,
    cli: &'static str,
}

/// One target for an archive-format check.
#[derive(Clone, Copy)]
struct TargetCase {
    target: &'static str,
}

/// Check non-Windows archive names use the package, target, and version.
#[rstest]
#[case::installer_tgz(FilenameCase { binary: ReleaseBinary::WhitakerInstaller, target: "x86_64-unknown-linux-gnu" })]
#[case::installer_macos(FilenameCase { binary: ReleaseBinary::WhitakerInstaller, target: "aarch64-apple-darwin" })]
#[case::cli_tgz(FilenameCase { binary: ReleaseBinary::Whitaker, target: "x86_64-unknown-linux-gnu" })]
#[case::cli_macos(FilenameCase { binary: ReleaseBinary::Whitaker, target: "aarch64-apple-darwin" })]
fn archive_filename_tgz_for_non_windows(#[case] case: FilenameCase) {
    let v = release_version("0.2.1");
    let t = TargetTriple::try_from(case.target).expect("valid target");
    let name = archive_filename(case.binary, &v, &t);
    let package = case.binary.package_name();
    assert!(
        has_tgz_suffix(Utf8Path::new(&name)),
        "expected .tgz suffix, got {name}"
    );
    assert!(
        name.starts_with(&format!("{package}-")),
        "expected {package} in name, got {name}"
    );
    assert!(
        name.contains(case.target),
        "expected target in name, got {name}"
    );
    assert!(
        name.contains("v0.2.1"),
        "expected version in name, got {name}"
    );
}

/// Check Windows archive names end in `.zip` for both executables.
#[rstest]
#[case::installer(ExpectedNameCase {
    binary: ReleaseBinary::WhitakerInstaller,
    expected: "whitaker-installer-x86_64-pc-windows-msvc-v0.2.1.zip",
})]
#[case::cli(ExpectedNameCase {
    binary: ReleaseBinary::Whitaker,
    expected: "whitaker-x86_64-pc-windows-msvc-v0.2.1.zip",
})]
fn archive_filename_zip_for_windows(#[case] case: ExpectedNameCase) {
    let v = release_version("0.2.1");
    let t = TargetTriple::try_from("x86_64-pc-windows-msvc").expect("valid target");
    assert_eq!(
        archive_filename(case.binary, &v, &t),
        case.expected,
        "the Windows archive name must match the binstall template"
    );
}

/// Check the inner directory name matches package, target, and version.
#[rstest]
#[case::linux(InnerDirCase {
    target: "x86_64-unknown-linux-gnu",
    expected: "whitaker-installer-x86_64-unknown-linux-gnu-v0.2.1",
})]
#[case::macos(InnerDirCase {
    target: "aarch64-apple-darwin",
    expected: "whitaker-installer-aarch64-apple-darwin-v0.2.1",
})]
#[case::windows(InnerDirCase {
    target: "x86_64-pc-windows-msvc",
    expected: "whitaker-installer-x86_64-pc-windows-msvc-v0.2.1",
})]
fn inner_dir_name_matches_expected(#[case] case: InnerDirCase) {
    assert_eq!(
        inner_dir_name(
            ReleaseBinary::WhitakerInstaller,
            &release_version("0.2.1"),
            &TargetTriple::try_from(case.target).expect("valid target")
        ),
        case.expected,
        "the inner directory must combine package, target, and version"
    );
}

/// Check the inner directory uses the root CLI package name.
#[test]
fn inner_dir_name_uses_the_root_cli_package() {
    assert_eq!(
        inner_dir_name(
            ReleaseBinary::Whitaker,
            &release_version("0.4.0"),
            &TargetTriple::try_from("aarch64-apple-darwin").expect("valid target")
        ),
        "whitaker-aarch64-apple-darwin-v0.4.0",
        "the inner directory must start with the root CLI package name"
    );
}

/// Check binary names gain `.exe` only on Windows.
#[rstest]
#[case::linux(BinaryNamesCase { target: "x86_64-unknown-linux-gnu", installer: "whitaker-installer", cli: "whitaker" })]
#[case::macos(BinaryNamesCase { target: "aarch64-apple-darwin", installer: "whitaker-installer", cli: "whitaker" })]
#[case::windows(BinaryNamesCase { target: "x86_64-pc-windows-msvc", installer: "whitaker-installer.exe", cli: "whitaker.exe" })]
fn binary_filename_per_target(#[case] case: BinaryNamesCase) {
    let triple = TargetTriple::try_from(case.target).expect("valid target");
    assert_eq!(
        binary_filename(ReleaseBinary::WhitakerInstaller, &triple),
        case.installer,
        "installer binary name for {}",
        case.target
    );
    assert_eq!(
        binary_filename(ReleaseBinary::Whitaker, &triple),
        case.cli,
        "root CLI binary name for {}",
        case.target
    );
}

/// Check non-Windows targets use the `.tgz` archive format.
#[rstest]
#[case::linux_x86(TargetCase { target: "x86_64-unknown-linux-gnu" })]
#[case::linux_arm(TargetCase { target: "aarch64-unknown-linux-gnu" })]
#[case::macos_x86(TargetCase { target: "x86_64-apple-darwin" })]
#[case::macos_arm(TargetCase { target: "aarch64-apple-darwin" })]
fn archive_format_tgz_for_non_windows(#[case] case: TargetCase) {
    assert_eq!(
        archive_format(&TargetTriple::try_from(case.target).expect("valid target")),
        ArchiveFormat::Tgz,
        "non-Windows targets must use tgz archives"
    );
}

/// Check Windows targets use the `.zip` archive format.
#[test]
fn archive_format_zip_for_windows() {
    assert_eq!(
        archive_format(&TargetTriple::try_from("x86_64-pc-windows-msvc").expect("valid target")),
        ArchiveFormat::Zip,
        "Windows targets must use zip archives"
    );
}

#[cfg(test)]
#[path = "release_packaging_archive_tests.rs"]
mod archive_tests;
