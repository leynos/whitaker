//! Behaviour-driven tests for release archive packaging.
//!
//! TARGET: installer integration test; nextest class: nextest-fast (default profile runs it)
//!
//! These scenarios verify that the `release_packaging` module produces archives
//! matching the binstall `pkg-url` and `bin-dir` templates for both release
//! executables across all supported targets, and that error paths are handled
//! correctly.

use camino::Utf8PathBuf;
use cap_std::{ambient_authority, fs_utf8::Dir};
use rstest::fixture;
use rstest_bdd_macros::{given, scenario, then, when};
use whitaker_installer::{
    binstall_metadata,
    release_binary::ReleaseBinary,
    release_packaging::{
        self,
        ReleasePackageOutput,
        ReleasePackageParams,
        ReleasePackagingError,
        TargetTriple,
    },
    release_version::{InvalidReleaseVersion, ReleaseVersion},
};

mod release_support;

use release_support::read_archive_entries;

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
    temp_guard: Option<tempfile::TempDir>,
    temp_root: Option<Utf8PathBuf>,
    binary_path: Option<Utf8PathBuf>,
    package_output: Option<ReleasePackageOutput>,
    packaging_error: Option<ReleasePackagingError>,
    version_error: Option<InvalidReleaseVersion>,
}

/// Build an empty release world for one scenario.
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

/// Resolve a package name to its release executable.
fn binary_named(name: &str) -> Result<ReleaseBinary, String> {
    match name {
        "whitaker" => Ok(ReleaseBinary::Whitaker),
        "whitaker-installer" => Ok(ReleaseBinary::WhitakerInstaller),
        other => Err(format!("unknown release package {other:?}")),
    }
}

/// Record the package, version, and target for archive naming.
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

/// Record the package and target for packaging scenarios.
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
    let root = Utf8PathBuf::try_from(temp.path().to_owned())
        .map_err(|_| String::from("temporary directory path must be UTF-8"))?;
    let bin_name = release_packaging::binary_filename(world_binary(world)?, &world_target(world)?);
    let binary_path = root.join(&bin_name);
    let dir = Dir::open_ambient_dir(&root, ambient_authority())
        .map_err(|error| format!("open temp dir: {error}"))?;
    dir.write(&bin_name, b"fake-binary")
        .map_err(|error| format!("write fake binary: {error}"))?;
    world.binary_path = Some(binary_path);
    world.temp_root = Some(root);
    world.temp_guard = Some(temp);
    Ok(())
}

/// Stage a fake installer binary for the world's target.
#[given("a fake installer binary exists")]
fn given_fake_installer_binary_exists(world: &mut ReleaseWorld) -> Result<(), String> {
    stage_fake_binary(world)
}

/// Stage a fake binary for the world's package and target.
#[given("a fake binary exists")]
fn given_fake_binary_exists(world: &mut ReleaseWorld) -> Result<(), String> {
    stage_fake_binary(world)
}

/// Record a binary path that does not exist in a fresh temp directory.
#[given("the binary path does not exist")]
fn given_binary_missing(world: &mut ReleaseWorld) -> Result<(), String> {
    let temp = tempfile::tempdir().map_err(|error| format!("create temp dir: {error}"))?;
    let root = Utf8PathBuf::try_from(temp.path().to_owned())
        .map_err(|_| String::from("temporary directory path must be UTF-8"))?;
    world.binary_path = Some(root.join("does-not-exist"));
    world.temp_root = Some(root);
    world.temp_guard = Some(temp);
    Ok(())
}

/// Compute the archive filename for the world's package, version, and target.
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
    let output_dir = world
        .temp_root
        .clone()
        .ok_or_else(|| String::from("temp root set"))?;
    let binary_path = world
        .binary_path
        .clone()
        .ok_or_else(|| String::from("binary path set"))?;

    let params = ReleasePackageParams {
        binary: world_binary(world)?,
        version,
        target,
        binary_path,
        output_dir,
    };

    match release_packaging::package_release_binary(&params) {
        Ok(output) => world.package_output = Some(output),
        Err(e) => world.packaging_error = Some(e),
    }
    Ok(())
}

/// Package the world's installer binary.
#[when("the installer is packaged")]
fn when_installer_packaged(world: &mut ReleaseWorld) -> Result<(), String> {
    attempt_packaging(world)
}

/// Package the world's binary and record the outcome.
#[when("the binary is packaged")]
fn when_binary_packaged(world: &mut ReleaseWorld) -> Result<(), String> { attempt_packaging(world) }

/// Attempt packaging and record its outcome.
#[when("packaging is attempted")]
fn when_packaging_attempted(world: &mut ReleaseWorld) -> Result<(), String> {
    attempt_packaging(world)
}

/// Parse a raw release version and record any validation error.
#[when("the release version \"{raw}\" is parsed")]
fn when_release_version_parsed(world: &mut ReleaseWorld, raw: String) {
    match ReleaseVersion::try_from(raw) {
        Ok(_) => world.version_error = None,
        Err(error) => world.version_error = Some(error),
    }
}

/// Assert the computed archive filename matches the expected name.
#[then("the archive filename is \"{expected}\"")]
fn then_archive_filename_is(world: &mut ReleaseWorld, expected: String) {
    assert_eq!(
        world.computed_filename, expected,
        "archive filename mismatch"
    );
}

/// Assert the produced archive contains the expected member path.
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

/// Assert the binstall URL ends with the computed archive filename.
#[then("the binstall pkg-url ends with the archive filename")]
fn then_binstall_url_ends_with_filename(world: &mut ReleaseWorld) {
    let url = binstall_metadata::expand_pkg_url(&world.version, &world.target);
    let filename = &world.computed_filename;
    assert!(
        url.ends_with(filename.as_str()),
        "expected URL to end with '{filename}', got '{url}'"
    );
}

/// Assert packaging failed with a missing-binary error.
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

/// Assert version validation rejected the input and named it.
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
// Scenario bindings
// ---------------------------------------------------------------------------

/// Bind the Linux archive-filename scenario.
#[scenario(
    path = "tests/features/installer_release.feature",
    name = "Archive filename uses tgz for Linux target"
)]
fn scenario_archive_filename_tgz(world: ReleaseWorld) { let _ = world; }

/// Bind the Windows archive-filename scenario.
#[scenario(
    path = "tests/features/installer_release.feature",
    name = "Archive filename uses zip for Windows target"
)]
fn scenario_archive_filename_zip(world: ReleaseWorld) { let _ = world; }

/// Bind the Unix archive-structure scenario.
#[scenario(
    path = "tests/features/installer_release.feature",
    name = "Archive contains correct directory structure for Unix"
)]
fn scenario_archive_structure_unix(world: ReleaseWorld) { let _ = world; }

/// Bind the Windows `.exe` archive scenario.
#[scenario(
    path = "tests/features/installer_release.feature",
    name = "Windows archive contains exe binary"
)]
fn scenario_archive_structure_windows(world: ReleaseWorld) { let _ = world; }

/// Bind the binstall URL template scenario.
#[scenario(
    path = "tests/features/installer_release.feature",
    name = "Archive filename matches binstall pkg-url template"
)]
fn scenario_binstall_url_match(world: ReleaseWorld) { let _ = world; }

/// Bind the missing-binary rejection scenario.
#[scenario(
    path = "tests/features/installer_release.feature",
    name = "Packaging rejects missing binary"
)]
fn scenario_packaging_rejects_missing(world: ReleaseWorld) { let _ = world; }

/// Bind the root CLI Linux archive-name scenario.
#[scenario(
    path = "tests/features/installer_release.feature",
    name = "Root CLI archive filename uses tgz for Linux target"
)]
fn scenario_root_cli_filename_tgz(world: ReleaseWorld) { let _ = world; }

/// Bind the root CLI Windows `.exe` scenario.
#[scenario(
    path = "tests/features/installer_release.feature",
    name = "Root CLI Windows archive contains the exe binary"
)]
fn scenario_root_cli_windows_exe(world: ReleaseWorld) { let _ = world; }

/// Bind the installer archive immutability scenario.
#[scenario(
    path = "tests/features/installer_release.feature",
    name = "Installer archive is unchanged by the root CLI support"
)]
fn scenario_installer_unchanged(world: ReleaseWorld) { let _ = world; }

/// Bind the escaping-version rejection scenario.
#[scenario(
    path = "tests/features/installer_release.feature",
    name = "A version that escapes the output directory is refused"
)]
fn scenario_version_refused(world: ReleaseWorld) { let _ = world; }
