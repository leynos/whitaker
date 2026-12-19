//! Behaviour-driven tests for release archive packaging.
//!
//! TARGET: installer integration test; nextest class: nextest-fast (default profile runs it)
//!
//! These scenarios verify that the `release_packaging` module produces archives
//! matching the binstall `pkg-url` and `bin-dir` templates for both release
//! executables across all supported targets, and that error paths are handled
//! correctly.

use std::path::PathBuf;

use rstest::fixture;
use rstest_bdd_macros::{given, scenario, then, when};
use whitaker_installer::{
    binstall_metadata,
    release_binary::ReleaseBinary,
    release_packaging::{
        self,
        ArchiveFormat,
        ReleasePackageOutput,
        ReleasePackageParams,
        ReleasePackagingError,
        TargetTriple,
    },
    release_version::{InvalidReleaseVersion, ReleaseVersion},
};

// ---------------------------------------------------------------------------
// World type
// ---------------------------------------------------------------------------

/// Mutable state threaded through Gherkin steps.
#[derive(Default)]
struct ReleaseWorld {
    binary: Option<ReleaseBinary>,
    version: String,
    target: String,
    computed_filename: String,
    temp_dir: Option<tempfile::TempDir>,
    binary_path: Option<PathBuf>,
    package_output: Option<ReleasePackageOutput>,
    packaging_error: Option<ReleasePackagingError>,
    version_error: Option<InvalidReleaseVersion>,
}

#[whitaker_test_macros::allow_fixture_expansion_lints]
#[fixture]
fn world() -> ReleaseWorld { ReleaseWorld::default() }

/// Return the world's release binary, which every scenario must have named.
fn world_binary(world: &ReleaseWorld) -> Result<ReleaseBinary, String> {
    world
        .binary
        .ok_or_else(|| String::from("the scenario did not name a package"))
}

// ---------------------------------------------------------------------------
// Step definitions
// ---------------------------------------------------------------------------

fn binary_named(name: &str) -> Result<ReleaseBinary, String> {
    match name {
        "whitaker" => Ok(ReleaseBinary::Whitaker),
        "whitaker-installer" => Ok(ReleaseBinary::WhitakerInstaller),
        other => Err(format!("unknown release package {other:?}")),
    }
}

#[given("package \"{package}\", version \"{version}\" and target \"{target}\"")]
fn given_package_version_and_target(
    world: &mut ReleaseWorld,
    package: String,
    version: String,
    target: String,
) -> Result<(), String> {
    world.binary = Some(binary_named(&package)?);
    world.version = version;
    world.target = target;
    Ok(())
}

#[given("package \"{package}\" and target \"{target}\"")]
fn given_package_and_target(
    world: &mut ReleaseWorld,
    package: String,
    target: String,
) -> Result<(), String> {
    world.binary = Some(binary_named(&package)?);
    world.target = target;
    Ok(())
}

/// Parse the world's target string, reporting a descriptive error on failure.
fn world_target(world: &ReleaseWorld) -> Result<TargetTriple, String> {
    TargetTriple::try_from(world.target.as_str())
        .map_err(|error| format!("invalid target '{}': {error}", world.target))
}

/// Parse the world's version, reporting a descriptive error on failure.
fn world_version(world: &ReleaseWorld) -> Result<ReleaseVersion, String> {
    ReleaseVersion::try_from(world.version.as_str())
        .map_err(|error| format!("invalid version '{}': {error}", world.version))
}

/// Stage a fake binary named for the world's package and target.
fn stage_fake_binary(world: &mut ReleaseWorld) -> Result<(), String> {
    let temp = tempfile::tempdir().map_err(|error| format!("create temp dir: {error}"))?;
    let bin_name = release_packaging::binary_filename(world_binary(world)?, &world_target(world)?);
    let binary_path = temp.path().join(&bin_name);
    std::fs::write(&binary_path, b"fake-binary")
        .map_err(|error| format!("write fake binary: {error}"))?;
    world.binary_path = Some(binary_path);
    world.temp_dir = Some(temp);
    Ok(())
}

#[given("a fake installer binary exists")]
fn given_fake_installer_binary_exists(world: &mut ReleaseWorld) -> Result<(), String> {
    stage_fake_binary(world)
}

#[given("a fake binary exists")]
fn given_fake_binary_exists(world: &mut ReleaseWorld) -> Result<(), String> {
    stage_fake_binary(world)
}

#[given("the binary path does not exist")]
fn given_binary_missing(world: &mut ReleaseWorld) -> Result<(), String> {
    let temp = tempfile::tempdir().map_err(|error| format!("create temp dir: {error}"))?;
    world.binary_path = Some(temp.path().join("does-not-exist"));
    world.temp_dir = Some(temp);
    Ok(())
}

#[when("the archive filename is computed")]
fn when_archive_filename_computed(world: &mut ReleaseWorld) -> Result<(), String> {
    world.computed_filename = release_packaging::archive_filename(
        world_binary(world)?,
        &world_version(world)?,
        &world_target(world)?,
    );
    Ok(())
}

/// Run the packaging pipeline and store the result in the world.
fn attempt_packaging(world: &mut ReleaseWorld) -> Result<(), String> {
    let target = world_target(world)?;
    let version = world_version(world)?;
    let temp_dir = world
        .temp_dir
        .as_ref()
        .ok_or_else(|| String::from("temp dir set"))?;
    let binary_path = world
        .binary_path
        .as_ref()
        .ok_or_else(|| String::from("binary path set"))?;

    let params = ReleasePackageParams {
        binary: world_binary(world)?,
        version,
        target,
        binary_path: binary_path.clone(),
        output_dir: temp_dir.path().to_path_buf(),
    };

    match release_packaging::package_release_binary(&params) {
        Ok(output) => world.package_output = Some(output),
        Err(e) => world.packaging_error = Some(e),
    }
    Ok(())
}

#[when("the installer is packaged")]
fn when_installer_packaged(world: &mut ReleaseWorld) -> Result<(), String> {
    attempt_packaging(world)
}

#[when("the binary is packaged")]
fn when_binary_packaged(world: &mut ReleaseWorld) -> Result<(), String> { attempt_packaging(world) }

#[when("packaging is attempted")]
fn when_packaging_attempted(world: &mut ReleaseWorld) -> Result<(), String> {
    attempt_packaging(world)
}

#[when("the release version \"{raw}\" is parsed")]
fn when_release_version_parsed(world: &mut ReleaseWorld, raw: String) {
    match ReleaseVersion::try_from(raw) {
        Ok(_) => world.version_error = None,
        Err(error) => world.version_error = Some(error),
    }
}

#[then("the archive filename is \"{expected}\"")]
fn then_archive_filename_is(world: &mut ReleaseWorld, expected: String) {
    assert_eq!(
        world.computed_filename, expected,
        "archive filename mismatch"
    );
}

#[then("the archive contains \"{expected_path}\"")]
fn then_archive_contains(world: &mut ReleaseWorld, expected_path: String) -> Result<(), String> {
    let format = release_packaging::archive_format(&world_target(world)?);
    let output = world
        .package_output
        .as_ref()
        .ok_or_else(|| String::from("package output should be set"))?;

    let entries = read_archive_entries(&output.archive_path, format)?;

    if entries.contains(&expected_path) {
        Ok(())
    } else {
        Err(format!(
            "expected archive to contain '{expected_path}', found: {entries:?}"
        ))
    }
}

#[then("the binstall pkg-url ends with the archive filename")]
fn then_binstall_url_ends_with_filename(world: &mut ReleaseWorld) {
    let url = binstall_metadata::expand_pkg_url(&world.version, &world.target);
    let filename = &world.computed_filename;
    assert!(
        url.ends_with(filename.as_str()),
        "expected URL to end with '{filename}', got '{url}'"
    );
}

#[then("a packaging error is returned")]
fn then_packaging_error_returned(world: &mut ReleaseWorld) -> Result<(), String> {
    let err = world
        .packaging_error
        .as_ref()
        .ok_or_else(|| String::from("expected packaging to fail, but it succeeded"))?;
    if matches!(err, ReleasePackagingError::BinaryNotFound(_)) {
        Ok(())
    } else {
        Err(format!("expected BinaryNotFound, got {err:?}"))
    }
}

#[then("an invalid release version error names \"{raw}\"")]
fn then_invalid_version_names(world: &mut ReleaseWorld, raw: String) -> Result<(), String> {
    let error = world
        .version_error
        .as_ref()
        .ok_or_else(|| String::from("expected the version to be rejected, but it was accepted"))?;
    if error.version == raw {
        Ok(())
    } else {
        Err(format!(
            "expected the error to name {raw:?}, named {:?}",
            error.version
        ))
    }
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// Read entry paths from an archive file.
///
/// # Errors
///
/// Returns an error when the archive cannot be opened or its entries read.
fn read_archive_entries(
    path: &std::path::Path,
    format: ArchiveFormat,
) -> Result<Vec<String>, String> {
    match format {
        ArchiveFormat::Tgz => read_tgz_entries(path),
        ArchiveFormat::Zip => read_zip_entries(path),
    }
}

/// Read entry paths from a `.tgz` archive.
fn read_tgz_entries(path: &std::path::Path) -> Result<Vec<String>, String> {
    let file = std::fs::File::open(path).map_err(|error| format!("open tgz: {error}"))?;
    let gz = flate2::read::GzDecoder::new(file);
    let mut archive = tar::Archive::new(gz);
    archive
        .entries()
        .map_err(|error| format!("list tgz entries: {error}"))?
        .map(|entry| {
            let archive_entry = entry.map_err(|error| format!("read tar entry: {error}"))?;
            let entry_path = archive_entry
                .path()
                .map_err(|error| format!("read tar entry path: {error}"))?;
            Ok(entry_path.to_string_lossy().into_owned())
        })
        .collect()
}

/// Read entry paths from a `.zip` archive.
fn read_zip_entries(path: &std::path::Path) -> Result<Vec<String>, String> {
    let file = std::fs::File::open(path).map_err(|error| format!("open zip: {error}"))?;
    let archive =
        zip::ZipArchive::new(file).map_err(|error| format!("open zip archive: {error}"))?;
    (0..archive.len())
        .map(|index| {
            archive
                .name_for_index(index)
                .map(ToOwned::to_owned)
                .ok_or_else(|| format!("zip entry {index} has no name"))
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Scenario bindings
// ---------------------------------------------------------------------------

#[scenario(
    path = "tests/features/installer_release.feature",
    name = "Archive filename uses tgz for Linux target"
)]
fn scenario_archive_filename_tgz(world: ReleaseWorld) { let _ = world; }

#[scenario(
    path = "tests/features/installer_release.feature",
    name = "Archive filename uses zip for Windows target"
)]
fn scenario_archive_filename_zip(world: ReleaseWorld) { let _ = world; }

#[scenario(
    path = "tests/features/installer_release.feature",
    name = "Archive contains correct directory structure for Unix"
)]
fn scenario_archive_structure_unix(world: ReleaseWorld) { let _ = world; }

#[scenario(
    path = "tests/features/installer_release.feature",
    name = "Windows archive contains exe binary"
)]
fn scenario_archive_structure_windows(world: ReleaseWorld) { let _ = world; }

#[scenario(
    path = "tests/features/installer_release.feature",
    name = "Archive filename matches binstall pkg-url template"
)]
fn scenario_binstall_url_match(world: ReleaseWorld) { let _ = world; }

#[scenario(
    path = "tests/features/installer_release.feature",
    name = "Packaging rejects missing binary"
)]
fn scenario_packaging_rejects_missing(world: ReleaseWorld) { let _ = world; }

#[scenario(
    path = "tests/features/installer_release.feature",
    name = "Root CLI archive filename uses tgz for Linux target"
)]
fn scenario_root_cli_filename_tgz(world: ReleaseWorld) { let _ = world; }

#[scenario(
    path = "tests/features/installer_release.feature",
    name = "Root CLI Windows archive contains the exe binary"
)]
fn scenario_root_cli_windows_exe(world: ReleaseWorld) { let _ = world; }

#[scenario(
    path = "tests/features/installer_release.feature",
    name = "Installer archive is unchanged by the root CLI support"
)]
fn scenario_installer_unchanged(world: ReleaseWorld) { let _ = world; }

#[scenario(
    path = "tests/features/installer_release.feature",
    name = "A version that escapes the output directory is refused"
)]
fn scenario_version_refused(world: ReleaseWorld) { let _ = world; }
