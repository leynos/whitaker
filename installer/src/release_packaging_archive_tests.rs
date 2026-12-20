//! Archive-creation, binstall cross-check, and content tests for release
//! packaging.
//!
//! Split from `release_packaging_tests` to keep each file under the
//! 400-line limit. The naming fixtures and readers live in the parent module
//! and are shared through `super::`.

use std::io::Read;

use camino::{Utf8Path, Utf8PathBuf};
#[cfg(unix)]
use cap_std::{ambient_authority, fs_utf8::Dir};
use rstest::rstest;

use super::{
    ArchiveFormat,
    ReleaseBinary,
    ReleasePackageParams,
    TargetTriple,
    archive_format,
    has_tgz_suffix,
    open_archive,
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

/// One packager invocation's inputs and the archive layout it must produce.
#[derive(Clone, Copy)]
struct ArchiveCase {
    binary: ReleaseBinary,
    target: &'static str,
    content: &'static [u8],
    expected_name: &'static str,
    expected_entry: &'static str,
}

/// Check each executable and target produces its named archive and single member.
#[rstest]
#[case::installer_linux(ArchiveCase {
    binary: ReleaseBinary::WhitakerInstaller,
    target: "x86_64-unknown-linux-gnu",
    content: b"fake-binary-content",
    expected_name: "whitaker-installer-x86_64-unknown-linux-gnu-v0.2.1.tgz",
    expected_entry: "whitaker-installer-x86_64-unknown-linux-gnu-v0.2.1/whitaker-installer",
})]
#[case::installer_windows(ArchiveCase {
    binary: ReleaseBinary::WhitakerInstaller,
    target: "x86_64-pc-windows-msvc",
    content: b"fake-exe-content",
    expected_name: "whitaker-installer-x86_64-pc-windows-msvc-v0.2.1.zip",
    expected_entry: "whitaker-installer-x86_64-pc-windows-msvc-v0.2.1/whitaker-installer.exe",
})]
#[case::cli_linux(ArchiveCase {
    binary: ReleaseBinary::Whitaker,
    target: "x86_64-unknown-linux-gnu",
    content: b"fake-cli-content",
    expected_name: "whitaker-x86_64-unknown-linux-gnu-v0.2.1.tgz",
    expected_entry: "whitaker-x86_64-unknown-linux-gnu-v0.2.1/whitaker",
})]
#[case::cli_windows(ArchiveCase {
    binary: ReleaseBinary::Whitaker,
    target: "x86_64-pc-windows-msvc",
    content: b"fake-cli-exe",
    expected_name: "whitaker-x86_64-pc-windows-msvc-v0.2.1.zip",
    expected_entry: "whitaker-x86_64-pc-windows-msvc-v0.2.1/whitaker.exe",
})]
fn package_release_binary_creates_archive(#[case] case: ArchiveCase) {
    let fixture = packaging_fixture(case.binary, case.target, case.content)
        .expect("packaging fixture should be staged");
    let params = params_from_fixture(case.binary, &fixture, &release_version("0.2.1"));
    let output = package_release_binary(&params).expect("packaging should succeed");
    assert!(output.archive_path.exists(), "archive should exist");
    assert_eq!(
        output.archive_name, case.expected_name,
        "the archive name must match the binstall template"
    );

    let entries = if has_tgz_suffix(Utf8Path::new(case.expected_name)) {
        read_tgz_entry_paths(&output.archive_path).expect("tgz archive should list entries")
    } else {
        read_zip_entry_names(&output.archive_path).expect("zip archive should list entries")
    };
    assert_eq!(entries.len(), 1, "expected 1 entry, got {entries:?}");
    let entry = entries.first().expect("archive should contain one entry");
    assert_eq!(
        entry, case.expected_entry,
        "the archive must hold the binary at its binstall member path"
    );
}

/// Check packaging refuses a binary path that does not exist.
#[test]
fn package_release_binary_rejects_missing_binary() {
    let temp = tempfile::tempdir().expect("temp dir");
    let root = Utf8PathBuf::try_from(temp.path().to_owned()).expect("temp path must be UTF-8");
    let missing = root.join("does-not-exist");

    let params = ReleasePackageParams {
        binary: ReleaseBinary::Whitaker,
        version: release_version("0.4.0"),
        target: TargetTriple::try_from("x86_64-unknown-linux-gnu").expect("valid target"),
        binary_path: missing.clone(),
        output_dir: root,
    };

    let err = package_release_binary(&params).expect_err("should fail");
    assert!(
        matches!(err, ReleasePackagingError::BinaryNotFound(ref p) if *p == missing),
        "expected BinaryNotFound, got {err:?}"
    );
}

/// Check an output path below a regular file surfaces an I/O error.
#[cfg(unix)]
#[test]
fn package_release_binary_returns_io_error_for_unwritable_output() {
    let temp = tempfile::tempdir().expect("temp dir");
    let root = Utf8PathBuf::try_from(temp.path().to_owned()).expect("temp path must be UTF-8");
    let dir = Dir::open_ambient_dir(&root, ambient_authority()).expect("open temp dir");
    dir.write("whitaker-installer", b"content")
        .expect("write binary");
    let binary = root.join("whitaker-installer");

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

/// One target and version for a binstall-template comparison.
#[derive(Clone, Copy)]
struct TemplateCase {
    target: &'static str,
    version: &'static str,
}

/// Check generated archive names match the installer's binstall URL template.
#[rstest]
#[case::linux(TemplateCase { target: "x86_64-unknown-linux-gnu", version: "0.2.1" })]
#[case::windows(TemplateCase { target: "x86_64-pc-windows-msvc", version: "0.2.1" })]
#[case::macos_arm(TemplateCase { target: "aarch64-apple-darwin", version: "1.0.0" })]
fn archive_name_matches_binstall_template(#[case] case: TemplateCase) {
    let v = release_version(case.version);
    let t = TargetTriple::try_from(case.target).expect("valid target");
    let name = archive_filename(ReleaseBinary::WhitakerInstaller, &v, &t);
    let url = binstall_metadata::expand_pkg_url(case.version, case.target);
    assert!(
        url.ends_with(&name),
        "expected binstall URL to end with archive filename\n  URL:  {url}\n  name: {name}"
    );
}

/// One target whose binstall `bin-dir` path is checked against its archive.
#[derive(Clone, Copy)]
struct TargetCase {
    target: &'static str,
}

/// Check every target's `bin-dir` path names an entry of its packaged archive.
///
/// cargo-binstall resolves the binary from the `bin-dir` template, so a
/// mismatch (such as a missing `.exe` on Windows, #592) installs nothing. The
/// root CLI's `bin-dir` is the installer's with its own package name, so both
/// are checked against the same template.
#[rstest]
#[case::linux_x86(TargetCase { target: "x86_64-unknown-linux-gnu" })]
#[case::linux_arm(TargetCase { target: "aarch64-unknown-linux-gnu" })]
#[case::macos_x86(TargetCase { target: "x86_64-apple-darwin" })]
#[case::macos_arm(TargetCase { target: "aarch64-apple-darwin" })]
#[case::windows(TargetCase { target: "x86_64-pc-windows-msvc" })]
fn bin_dir_path_exists_in_packaged_archive(#[case] case: TargetCase) {
    for binary in ReleaseBinary::ALL {
        let fixture =
            packaging_fixture(binary, case.target, b"payload").expect("packaging fixture");
        let version = release_version("0.2.1");
        let params = params_from_fixture(binary, &fixture, &version);
        let output = package_release_binary(&params).expect("packaging");
        let release = binstall_metadata::release_for(binary, &version, &params.target);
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

/// Check a `.tgz` archive round-trips the binary payload unchanged.
#[test]
fn tgz_archive_preserves_binary_content() {
    let content = b"binary-payload-12345";
    let fixture = packaging_fixture(
        ReleaseBinary::Whitaker,
        "aarch64-unknown-linux-gnu",
        content,
    )
    .expect("packaging fixture should be staged");
    let params = params_from_fixture(ReleaseBinary::Whitaker, &fixture, &release_version("0.2.1"));

    let output = package_release_binary(&params).expect("packaging");
    let file = open_archive(&output.archive_path).expect("open archive");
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
    assert_eq!(
        extracted.as_slice(),
        content,
        "the archive entry must preserve the binary content"
    );
}
