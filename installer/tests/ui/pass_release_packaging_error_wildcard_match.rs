//! Compile-pass guard for the release packaging public API.
//!
//! The `#[non_exhaustive]` attribute permits downstream wildcard matches, which
//! must stay source-compatible when a new variant appears. The same fixture
//! pins the public `release_packaging`, `release_binary`, and
//! `release_version` items downstream crates depend on.

use whitaker_installer::{
    artefact::target::TargetTriple,
    binstall_metadata::release_for,
    release_binary::ReleaseBinary,
    release_packaging::{ReleasePackagingError, archive_filename},
    release_version::ReleaseVersion,
};

/// Match every packaging error, including future variants, with a wildcard.
fn error_kind(error: &ReleasePackagingError) -> &'static str {
    match error {
        ReleasePackagingError::Io(_) => "I/O",
        ReleasePackagingError::BinaryNotFound(_) => "binary not found",
        ReleasePackagingError::Zip(_) => "ZIP",
        _ => "other",
    }
}

/// Exercise the public release identity, version, archival, and metadata helpers.
fn release_archive_name() -> String {
    let version = ReleaseVersion::try_from("0.4.0").expect("valid version");
    let target = TargetTriple::try_from("x86_64-unknown-linux-gnu").expect("valid target");
    let release = release_for(ReleaseBinary::Whitaker, &version, &target);
    assert_eq!(
        release.package_name, "whitaker",
        "release_for must translate the root CLI's package name"
    );
    archive_filename(ReleaseBinary::Whitaker, &version, &target)
}

/// Keep the wildcard match and public API helpers reachable.
fn main() {
    let _ = error_kind;
    let _ = release_archive_name;
}
