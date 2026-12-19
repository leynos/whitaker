//! Process-level checks for the release-executable packager CLI.
//!
//! TARGET: installer integration test; nextest class: nextest-fast (default profile runs it)

use std::{
    fs,
    io::Read,
    path::Path,
    process::{Command, Output},
};

use rstest::rstest;
use tempfile::tempdir;

/// Distinctive payload written into each fake release binary.
const FIXTURE_CONTENT: &[u8] = b"distinctive-release-binary-payload\x00\x01\x02";

/// One archive member read back from a packaged archive.
struct ArchiveMember {
    /// The member path stored in the archive.
    path: String,
    /// Whether the entry is a regular file.
    is_regular: bool,
    /// The member bytes.
    content: Vec<u8>,
    /// The Unix mode bits recorded on the entry, when available.
    mode: Option<u32>,
}

/// Assert that a packaging CLI succeeded and reported its output path.
fn assert_success(output: &Output, command: &str) {
    assert!(
        output.status.success(),
        "{command} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        String::from_utf8_lossy(&output.stdout).contains("Created "),
        "{command} did not report its output path"
    );
    assert!(
        output.stderr.is_empty(),
        "{command} wrote to stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

/// Read the members of a `.tgz` archive for layout assertions.
fn read_tgz_members(archive_path: &Path) -> Result<Vec<ArchiveMember>, Box<dyn std::error::Error>> {
    let file = fs::File::open(archive_path)?;
    let decoder = flate2::read::GzDecoder::new(file);
    let mut archive = tar::Archive::new(decoder);
    let mut members = Vec::new();
    for entry_result in archive.entries()? {
        let mut entry = entry_result?;
        let path = entry.path()?.to_string_lossy().into_owned();
        let entry_type = entry.header().entry_type();
        let mode = entry.header().mode().ok();
        let mut content = Vec::new();
        entry.read_to_end(&mut content)?;
        members.push(ArchiveMember {
            path,
            is_regular: entry_type.is_file(),
            content,
            mode,
        });
    }
    Ok(members)
}

/// Read the members of a `.zip` archive for layout assertions.
fn read_zip_members(archive_path: &Path) -> Result<Vec<ArchiveMember>, Box<dyn std::error::Error>> {
    let file = fs::File::open(archive_path)?;
    let mut archive = zip::ZipArchive::new(file)?;
    let mut members = Vec::new();
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index)?;
        let path = entry.name().to_owned();
        let mode = entry.unix_mode();
        let is_regular = !entry.is_dir();
        let mut content = Vec::new();
        entry.read_to_end(&mut content)?;
        members.push(ArchiveMember {
            path,
            is_regular,
            content,
            mode,
        });
    }
    Ok(members)
}

/// One packager invocation's inputs and the archive layout it must produce.
#[derive(Clone, Copy)]
struct ReleasePackagingCase {
    package: &'static str,
    target: &'static str,
    expected_archive: &'static str,
    expected_member: &'static str,
}

#[rstest]
#[case::installer_linux_x86(ReleasePackagingCase {
    package: "whitaker-installer",
    target: "x86_64-unknown-linux-gnu",
    expected_archive: "whitaker-installer-x86_64-unknown-linux-gnu-v0.4.0.tgz",
    expected_member: "whitaker-installer-x86_64-unknown-linux-gnu-v0.4.0/whitaker-installer",
})]
#[case::installer_linux_arm(ReleasePackagingCase {
    package: "whitaker-installer",
    target: "aarch64-unknown-linux-gnu",
    expected_archive: "whitaker-installer-aarch64-unknown-linux-gnu-v0.4.0.tgz",
    expected_member: "whitaker-installer-aarch64-unknown-linux-gnu-v0.4.0/whitaker-installer",
})]
#[case::installer_macos_x86(ReleasePackagingCase {
    package: "whitaker-installer",
    target: "x86_64-apple-darwin",
    expected_archive: "whitaker-installer-x86_64-apple-darwin-v0.4.0.tgz",
    expected_member: "whitaker-installer-x86_64-apple-darwin-v0.4.0/whitaker-installer",
})]
#[case::installer_macos_arm(ReleasePackagingCase {
    package: "whitaker-installer",
    target: "aarch64-apple-darwin",
    expected_archive: "whitaker-installer-aarch64-apple-darwin-v0.4.0.tgz",
    expected_member: "whitaker-installer-aarch64-apple-darwin-v0.4.0/whitaker-installer",
})]
#[case::installer_windows(ReleasePackagingCase {
    package: "whitaker-installer",
    target: "x86_64-pc-windows-msvc",
    expected_archive: "whitaker-installer-x86_64-pc-windows-msvc-v0.4.0.zip",
    expected_member: "whitaker-installer-x86_64-pc-windows-msvc-v0.4.0/whitaker-installer.exe",
})]
#[case::cli_linux_x86(ReleasePackagingCase {
    package: "whitaker",
    target: "x86_64-unknown-linux-gnu",
    expected_archive: "whitaker-x86_64-unknown-linux-gnu-v0.4.0.tgz",
    expected_member: "whitaker-x86_64-unknown-linux-gnu-v0.4.0/whitaker",
})]
#[case::cli_linux_arm(ReleasePackagingCase {
    package: "whitaker",
    target: "aarch64-unknown-linux-gnu",
    expected_archive: "whitaker-aarch64-unknown-linux-gnu-v0.4.0.tgz",
    expected_member: "whitaker-aarch64-unknown-linux-gnu-v0.4.0/whitaker",
})]
#[case::cli_macos_x86(ReleasePackagingCase {
    package: "whitaker",
    target: "x86_64-apple-darwin",
    expected_archive: "whitaker-x86_64-apple-darwin-v0.4.0.tgz",
    expected_member: "whitaker-x86_64-apple-darwin-v0.4.0/whitaker",
})]
#[case::cli_macos_arm(ReleasePackagingCase {
    package: "whitaker",
    target: "aarch64-apple-darwin",
    expected_archive: "whitaker-aarch64-apple-darwin-v0.4.0.tgz",
    expected_member: "whitaker-aarch64-apple-darwin-v0.4.0/whitaker",
})]
#[case::cli_windows(ReleasePackagingCase {
    package: "whitaker",
    target: "x86_64-pc-windows-msvc",
    expected_archive: "whitaker-x86_64-pc-windows-msvc-v0.4.0.zip",
    expected_member: "whitaker-x86_64-pc-windows-msvc-v0.4.0/whitaker.exe",
})]
fn package_installer_binary_creates_the_verified_release_archive(
    #[case] case: ReleasePackagingCase,
) {
    let temp_dir = tempdir().expect("temporary directory");
    let binary = temp_dir.path().join("fixture-release-binary");
    let output_dir = temp_dir.path().join("dist");
    fs::write(&binary, FIXTURE_CONTENT).expect("write fixture binary");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&binary, fs::Permissions::from_mode(0o755))
            .expect("mark fixture executable");
    }

    let output = Command::new(env!("CARGO_BIN_EXE_whitaker-package-installer"))
        .args([
            "--package",
            case.package,
            "--crate-version",
            "0.4.0",
            "--target",
            case.target,
            "--binary-path",
        ])
        .arg(&binary)
        .arg("--output-dir")
        .arg(&output_dir)
        .output()
        .expect("run package-installer binary");

    assert_success(&output, "whitaker-package-installer");
    let archive = output_dir.join(case.expected_archive);
    assert!(
        archive.is_file(),
        "the {} archive must be named exactly {}",
        case.package,
        case.expected_archive
    );
    assert_archive_holds_case(&archive, case);
}

/// Read a produced archive and assert its sole member matches `case`.
fn assert_archive_holds_case(archive: &Path, case: ReleasePackagingCase) {
    let read_result = if case.target.contains("windows") {
        read_zip_members(archive)
    } else {
        read_tgz_members(archive)
    };
    let Ok(members) = read_result else {
        panic!("read archive {}", case.expected_archive);
    };
    let paths: Vec<&str> = members.iter().map(|member| member.path.as_str()).collect();
    assert_eq!(
        paths.as_slice(),
        [case.expected_member],
        "archive {} must hold only {}",
        case.expected_archive,
        case.expected_member
    );
    let Some(member) = members.first() else {
        panic!("archive must hold one member");
    };
    assert!(
        member.is_regular,
        "archive member {} must be a regular file",
        case.expected_member
    );
    assert_eq!(
        member.content.as_slice(),
        FIXTURE_CONTENT,
        "archive member {} must preserve the fixture bytes",
        case.expected_member
    );
    if !case.target.contains("windows") {
        #[cfg(unix)]
        let expected_mode = Some(0o755);
        #[cfg(not(unix))]
        let expected_mode = Some(0o644);
        // Unix tar headers include the file-type bits; compare permissions.
        let permissions = member.mode.map(|mode| mode & 0o777);
        assert_eq!(
            permissions, expected_mode,
            "tgz member {} must record the expected mode bits",
            case.expected_member
        );
    }
}

#[test]
fn package_installer_binary_refuses_an_escaping_version() {
    let temp_dir = tempdir().expect("temporary directory");
    let binary = temp_dir.path().join("whitaker");
    let output_dir = temp_dir.path().join("dist");
    fs::write(&binary, b"fixture cli executable").expect("write fixture binary");

    let output = Command::new(env!("CARGO_BIN_EXE_whitaker-package-installer"))
        .args([
            "--package",
            "whitaker",
            "--crate-version",
            "../0.4.0",
            "--target",
            "x86_64-unknown-linux-gnu",
            "--binary-path",
        ])
        .arg(&binary)
        .arg("--output-dir")
        .arg(&output_dir)
        .output()
        .expect("run package-installer binary");

    assert!(
        !output.status.success(),
        "an escaping version must exit non-zero"
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("invalid release version"),
        "the diagnostic must name the invalid version, got: {stderr}"
    );
    assert!(
        !output_dir.exists(),
        "the output directory must not be created for a rejected version"
    );
}
