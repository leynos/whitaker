//! Archive-creation, binstall cross-check, and content tests for release
//! packaging.
//!
//! Split from `release_packaging_tests` to keep each file under the
//! 400-line limit. The naming fixtures and readers live in the parent module
//! and are shared through `super::`.

use std::{fs, io::Read};

use rstest::rstest;

use super::{
    ArchiveFormat,
    ReleaseBinary,
    ReleasePackageParams,
    TargetTriple,
    archive_format,
    has_tgz_suffix,
    package_release_binary,
    packaging_fixture,
    params_from_fixture,
    read_tgz_entry_paths,
    read_zip_entry_names,
    release_version,
};
use crate::{
    binstall_metadata,
    release_packaging::{ReleasePackagingError, archive_filename},
};

// ---------------------------------------------------------------------------
// Archive creation tests
// ---------------------------------------------------------------------------

#[rstest]
#[case::installer_linux(
    ReleaseBinary::WhitakerInstaller,
    "x86_64-unknown-linux-gnu",
    b"fake-binary-content" as &[u8],
    "whitaker-installer-x86_64-unknown-linux-gnu-v0.2.1.tgz",
    "whitaker-installer-x86_64-unknown-linux-gnu-v0.2.1/whitaker-installer",
)]
#[case::installer_windows(
    ReleaseBinary::WhitakerInstaller,
    "x86_64-pc-windows-msvc",
    b"fake-exe-content" as &[u8],
    "whitaker-installer-x86_64-pc-windows-msvc-v0.2.1.zip",
    "whitaker-installer-x86_64-pc-windows-msvc-v0.2.1/whitaker-installer.exe",
)]
#[case::cli_linux(
    ReleaseBinary::Whitaker,
    "x86_64-unknown-linux-gnu",
    b"fake-cli-content" as &[u8],
    "whitaker-x86_64-unknown-linux-gnu-v0.2.1.tgz",
    "whitaker-x86_64-unknown-linux-gnu-v0.2.1/whitaker",
)]
#[case::cli_windows(
    ReleaseBinary::Whitaker,
    "x86_64-pc-windows-msvc",
    b"fake-cli-exe" as &[u8],
    "whitaker-x86_64-pc-windows-msvc-v0.2.1.zip",
    "whitaker-x86_64-pc-windows-msvc-v0.2.1/whitaker.exe",
)]
fn package_release_binary_creates_archive(
    #[case] binary: ReleaseBinary,
    #[case] target: &str,
    #[case] content: &[u8],
    #[case] expected_name: &str,
    #[case] expected_entry: &str,
) {
    let fixture =
        packaging_fixture(binary, target, content).expect("packaging fixture should be staged");
    let params =
        params_from_fixture(&fixture, "0.2.1", target).expect("packaging params should build");
    let params = ReleasePackageParams { binary, ..params };
    let output = package_release_binary(&params).expect("packaging should succeed");
    assert!(output.archive_path.exists(), "archive should exist");
    assert_eq!(output.archive_name, expected_name);

    let entries = if has_tgz_suffix(expected_name) {
        read_tgz_entry_paths(&output.archive_path).expect("tgz archive should list entries")
    } else {
        read_zip_entry_names(&output.archive_path).expect("zip archive should list entries")
    };
    assert_eq!(entries.len(), 1, "expected 1 entry, got {entries:?}");
    let entry = entries.first().expect("archive should contain one entry");
    assert_eq!(entry, expected_entry);
}

#[test]
fn package_release_binary_rejects_missing_binary() {
    let temp = tempfile::tempdir().expect("temp dir");
    let missing = temp.path().join("does-not-exist");

    let params = ReleasePackageParams {
        binary: ReleaseBinary::Whitaker,
        version: release_version("0.4.0"),
        target: TargetTriple::try_from("x86_64-unknown-linux-gnu").expect("valid target"),
        binary_path: missing.clone(),
        output_dir: temp.path().to_path_buf(),
    };

    let err = package_release_binary(&params).expect_err("should fail");
    assert!(
        matches!(err, ReleasePackagingError::BinaryNotFound(ref p) if *p == missing),
        "expected BinaryNotFound, got {err:?}"
    );
}

#[cfg(unix)]
#[test]
fn package_release_binary_returns_io_error_for_unwritable_output() {
    let temp = tempfile::tempdir().expect("temp dir");
    let binary = temp.path().join("whitaker-installer");
    fs::write(&binary, b"content").expect("write");

    // Use a path nested under the binary file itself — a regular file
    // cannot be a directory, so create_dir_all will fail on all platforms.
    let unwritable = binary.join("impossible");

    let params = ReleasePackageParams {
        binary: ReleaseBinary::WhitakerInstaller,
        version: release_version("0.2.1"),
        target: TargetTriple::try_from("x86_64-unknown-linux-gnu").expect("valid target"),
        binary_path: binary,
        output_dir: unwritable,
    };

    let err = package_release_binary(&params).expect_err("should fail on unwritable output dir");
    assert!(
        matches!(err, ReleasePackagingError::Io(_)),
        "expected Io error, got {err:?}"
    );
}

// ---------------------------------------------------------------------------
// Cross-validation with binstall metadata
// ---------------------------------------------------------------------------

#[rstest]
#[case::linux("x86_64-unknown-linux-gnu", "0.2.1")]
#[case::windows("x86_64-pc-windows-msvc", "0.2.1")]
#[case::macos_arm("aarch64-apple-darwin", "1.0.0")]
fn archive_name_matches_binstall_template(#[case] target: &str, #[case] version: &str) {
    let v = release_version(version);
    let t = TargetTriple::try_from(target).expect("valid target");
    let name = archive_filename(ReleaseBinary::WhitakerInstaller, &v, &t);
    let url = binstall_metadata::expand_pkg_url(version, target);
    assert!(
        url.ends_with(&name),
        "expected binstall URL to end with archive filename\n  URL:  {url}\n  name: {name}"
    );
}

/// Every target's `bin-dir` path must name an entry of its packaged archive.
///
/// cargo-binstall resolves the binary from the `bin-dir` template, so a
/// mismatch (such as a missing `.exe` on Windows, #592) installs nothing. The
/// root CLI's `bin-dir` is the installer's with its own package name, so both
/// are checked against the same template.
#[rstest]
#[case::linux_x86("x86_64-unknown-linux-gnu")]
#[case::linux_arm("aarch64-unknown-linux-gnu")]
#[case::macos_x86("x86_64-apple-darwin")]
#[case::macos_arm("aarch64-apple-darwin")]
#[case::windows("x86_64-pc-windows-msvc")]
fn bin_dir_path_exists_in_packaged_archive(#[case] target: &str) {
    for binary in ReleaseBinary::ALL {
        let fixture = packaging_fixture(binary, target, b"payload").expect("packaging fixture");
        let params = params_from_fixture(&fixture, "0.2.1", target).expect("packaging params");
        let params = ReleasePackageParams { binary, ..params };
        let output = package_release_binary(&params).expect("packaging");
        let version = release_version("0.2.1");
        let release = binary.binstall_release(&version, &params.target);
        let expected = binstall_metadata::expand_bin_dir_for(release);
        let entries = match archive_format(&params.target) {
            ArchiveFormat::Tgz => read_tgz_entry_paths(&output.archive_path).expect("tgz entries"),
            ArchiveFormat::Zip => read_zip_entry_names(&output.archive_path).expect("zip entries"),
        };
        assert!(
            entries.contains(&expected),
            "binstall bin-dir resolves to {expected}, archive holds {entries:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// Tgz archive content verification
// ---------------------------------------------------------------------------

#[test]
fn tgz_archive_preserves_binary_content() {
    let content = b"binary-payload-12345";
    let fixture = packaging_fixture(
        ReleaseBinary::Whitaker,
        "aarch64-unknown-linux-gnu",
        content,
    )
    .expect("packaging fixture should be staged");
    let params = params_from_fixture(&fixture, "0.2.1", "aarch64-unknown-linux-gnu")
        .expect("packaging params should build");
    let params = ReleasePackageParams {
        binary: ReleaseBinary::Whitaker,
        ..params
    };

    let output = package_release_binary(&params).expect("packaging");
    let file = fs::File::open(&output.archive_path).expect("open");
    let gz = flate2::read::GzDecoder::new(file);
    let mut tar_archive = tar::Archive::new(gz);

    let mut entry = tar_archive
        .entries()
        .expect("entries")
        .next()
        .expect("one entry")
        .expect("valid entry");
    let mut extracted = Vec::new();
    entry.read_to_end(&mut extracted).expect("read");
    assert_eq!(extracted.as_slice(), content);
}
