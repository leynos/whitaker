//! Snapshot of the installer's archive naming, recorded before it is
//! generalized.
//!
//! Roadmap item 3.5.3 threads a release binary through the packaging module so
//! that the root `whitaker` executable can share it. Threading a parameter
//! through naming functions is exactly the refactor that can silently change
//! what the installer publishes (`REQ-INSTALLER-UNCHANGED`), and a snapshot
//! taken here on the unmodified tree turns any such change into a failing
//! test rather than a renamed release asset.
//!
//! The snapshot covers the four naming functions across every supported target
//! at a fixed version. It is deliberately asserted through the public module
//! rather than an internal helper, so a rename that changes the module's public
//! surface fails to compile here.

use rstest::{fixture, rstest};
use whitaker_installer::{
    artefact::target::TargetTriple,
    release_binary::ReleaseBinary,
    release_packaging::{
        ArchiveFormat,
        archive_filename,
        archive_format,
        binary_filename,
        inner_dir_name,
    },
    release_version::ReleaseVersion,
};

/// The version and target the snapshot records, pinned so the file is stable.
const SNAPSHOT_VERSION: &str = "0.3.0";

/// Convert a target name to the validated triple.
#[fixture]
fn snapshot_target() -> impl Fn(&str) -> TargetTriple {
    |target| TargetTriple::try_from(target).expect("snapshot target must be supported")
}

/// Check the installer's archive naming stays unchanged for every target.
#[rstest]
#[case::linux_x86("x86_64-unknown-linux-gnu")]
#[case::linux_arm("aarch64-unknown-linux-gnu")]
#[case::macos_x86("x86_64-apple-darwin")]
#[case::macos_arm("aarch64-apple-darwin")]
#[case::windows("x86_64-pc-windows-msvc")]
fn release_naming_is_unchanged(
    snapshot_target: impl Fn(&str) -> TargetTriple,
    #[case] target: &str,
) {
    let triple = snapshot_target(target);
    let version = ReleaseVersion::try_from(SNAPSHOT_VERSION).expect("valid snapshot version");
    let observed = format!(
        "archive={}\ndir={}\nbinary={}\nformat={}",
        archive_filename(ReleaseBinary::WhitakerInstaller, &version, &triple),
        inner_dir_name(ReleaseBinary::WhitakerInstaller, &version, &triple),
        binary_filename(ReleaseBinary::WhitakerInstaller, &triple),
        match archive_format(&triple) {
            ArchiveFormat::Tgz => "tgz",
            ArchiveFormat::Zip => "zip",
        },
    );
    insta::assert_snapshot!(format!("release_naming_{target}"), observed);
}
