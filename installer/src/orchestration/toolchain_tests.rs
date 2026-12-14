//! Tests for how an installer release picks its toolchain.

use camino::Utf8Path;
use cap_std::{ambient_authority, fs::Dir};

use super::channel::{
    SourceBuild,
    build_from_source,
    clone_pin_differing_from,
    resolve_toolchain,
    source_build_context,
};
use crate::{
    artefact::suite_ref::SuiteRef,
    cli::InstallArgs,
    clippy_snapshot::embedded_manifest,
    crate_name::CrateName,
    error::InstallerError,
    toolchain::Toolchain,
};

/// Create a temporary clone directory that pins `channel`, when given one.
fn clone_pinning(pinned: Option<&str>) -> tempfile::TempDir {
    let clone = tempfile::tempdir().expect("temporary clone directory");
    if let Some(channel) = pinned {
        let dir = Dir::open_ambient_dir(clone.path(), ambient_authority())
            .expect("open the temporary clone as a capability");
        dir.write(
            "rust-toolchain.toml",
            format!("[toolchain]\nchannel = \"{channel}\"\n"),
        )
        .expect("write the clone's rust-toolchain.toml");
    }
    clone
}

/// Resolve the embedded snapshot toolchain, not the clone's pinned nightly.
#[test]
fn default_channel_is_the_embedded_snapshot_toolchain_not_the_clone() {
    let clone = clone_pinning(Some("nightly-2099-01-01"));
    let root = Utf8Path::from_path(clone.path()).expect("UTF-8 temporary directory");

    let toolchain = resolve_toolchain(root, None).expect("toolchain should resolve");

    let embedded = embedded_manifest().expect("embedded manifest parses");
    assert_eq!(
        toolchain.channel(),
        embedded.toolchain,
        "the default channel must be the embedded snapshot toolchain"
    );
    assert_ne!(
        toolchain.channel(),
        "nightly-2099-01-01",
        "the clone's pin must not leak into the default channel"
    );
}

/// Resolve the embedded snapshot toolchain when the clone has no toolchain file.
#[test]
fn default_channel_needs_no_toolchain_file_in_the_clone() {
    let clone = clone_pinning(None);
    let root = Utf8Path::from_path(clone.path()).expect("UTF-8 temporary directory");

    let toolchain = resolve_toolchain(root, None).expect("toolchain should resolve");

    assert_eq!(
        toolchain.channel(),
        embedded_manifest()
            .expect("embedded manifest parses")
            .toolchain,
        "a clone with no toolchain file must still yield the embedded channel"
    );
}

/// Prefer the --toolchain override over the embedded snapshot.
#[test]
fn explicit_override_wins() {
    let root = Utf8Path::new(".");

    let toolchain =
        resolve_toolchain(root, Some("nightly-2025-09-18")).expect("toolchain should resolve");

    assert_eq!(
        toolchain.channel(),
        "nightly-2025-09-18",
        "an explicit --toolchain must outrank the embedded channel"
    );
}

/// Name the clone's channel when it differs from the installer's.
#[test]
fn a_clone_on_another_generation_is_named() {
    let clone = clone_pinning(Some("nightly-2099-01-01"));
    let root = Utf8Path::from_path(clone.path()).expect("UTF-8 temporary directory");

    let found = clone_pin_differing_from(root, "nightly-2025-09-18")
        .expect("a readable pin should not error");

    assert_eq!(
        found.as_deref(),
        Some("nightly-2099-01-01"),
        "the differing channel must be named"
    );
}

/// Stay silent when the clone and the installer agree or the clone names nothing.
#[test]
fn a_matching_or_absent_pin_is_no_skew() {
    let same = clone_pinning(Some("nightly-2025-09-18"));
    let none = clone_pinning(None);

    for (label, clone) in [("matching", &same), ("absent", &none)] {
        let root = Utf8Path::from_path(clone.path()).expect("UTF-8 temporary directory");
        assert_eq!(
            clone_pin_differing_from(root, "nightly-2025-09-18").expect("no detection error"),
            None,
            "a {label} pin must not count as skew"
        );
    }
}

/// Report an unreadable pin instead of treating it as no skew.
#[test]
fn an_unreadable_pin_is_an_error_not_silence() {
    let clone = tempfile::tempdir().expect("temporary clone directory");
    let dir = Dir::open_ambient_dir(clone.path(), ambient_authority())
        .expect("open the temporary clone as a capability");
    dir.write("rust-toolchain.toml", "[toolchain]\nnot a channel\n")
        .expect("write a toolchain file without a channel");
    let root = Utf8Path::from_path(clone.path()).expect("UTF-8 temporary directory");

    let outcome = clone_pin_differing_from(root, "nightly-2025-09-18");

    assert!(
        outcome.is_err(),
        "an unreadable pin must surface its error, got {outcome:?}"
    );
}

/// Build install arguments with the given channel override and suite pin.
fn args_with(toolchain: Option<&str>, suite_version: Option<&str>) -> InstallArgs {
    InstallArgs {
        toolchain: toolchain.map(str::to_owned),
        suite_version: suite_version
            .map(|reference| SuiteRef::try_from(reference).expect("a valid suite reference")),
        ..InstallArgs::default()
    }
}

/// Describe a source build of `root` with `toolchain`, staging into `root`.
fn inputs<'a>(
    root: &'a Utf8Path,
    toolchain: &'a Toolchain,
    requested_crates: &'a [CrateName],
) -> SourceBuild<'a> {
    SourceBuild {
        workspace_root: root,
        toolchain,
        target_dir: root,
        requested_crates,
    }
}

/// Refuse a default-branch source build whose clone pins another toolchain.
#[test]
fn the_default_branch_build_is_refused_when_the_clone_has_moved_on() {
    let clone = clone_pinning(Some("nightly-2099-01-01"));
    let root = Utf8Path::from_path(clone.path()).expect("UTF-8 temporary directory");
    let toolchain = Toolchain::with_override(root, "nightly-2025-09-18");

    let outcome = build_from_source(
        &args_with(None, None),
        &inputs(root, &toolchain, &[]),
        &mut Vec::new(),
    );

    assert!(
        matches!(
            &outcome,
            Err(InstallerError::ToolchainDetection { reason })
                if reason.contains("nightly-2099-01-01") && reason.contains("nightly-2025-09-18")
        ),
        "the build must stop naming both channels, got {outcome:?}"
    );
}

/// Let an explicit toolchain or a pinned suite build whatever the clone pins.
#[test]
fn an_explicit_toolchain_or_a_suite_pin_is_never_refused() {
    let clone = clone_pinning(Some("nightly-2099-01-01"));
    let root = Utf8Path::from_path(clone.path()).expect("UTF-8 temporary directory");
    let toolchain = Toolchain::with_override(root, "nightly-2025-09-18");

    for (label, args) in [
        ("--toolchain", args_with(Some("nightly-2099-01-01"), None)),
        ("--suite-version", args_with(None, Some("v0.3.0"))),
    ] {
        assert!(
            source_build_context(&args, &inputs(root, &toolchain, &[])).is_ok(),
            "{label} must bypass the generation check"
        );
    }
}

/// Build from a clone that pins the installer's own toolchain.
#[test]
fn a_matching_clone_is_not_refused() {
    let clone = clone_pinning(Some("nightly-2025-09-18"));
    let root = Utf8Path::from_path(clone.path()).expect("UTF-8 temporary directory");
    let toolchain = Toolchain::with_override(root, "nightly-2025-09-18");

    assert!(
        source_build_context(&args_with(None, None), &inputs(root, &toolchain, &[])).is_ok(),
        "a clone on the installer's generation must build"
    );
}

/// A path no platform can inspect: an interior NUL is invalid input everywhere.
const UNINSPECTABLE: &str = "uninspectable\0path";

/// Treat a clone path that cannot be inspected as an error, not as absence.
#[test]
fn a_clone_path_that_cannot_be_inspected_is_an_error_not_absence() {
    let outcome = clone_pin_differing_from(Utf8Path::new(UNINSPECTABLE), "nightly-2025-09-18");

    assert!(
        outcome.is_err(),
        "a metadata error must surface, not read as an absent pin; got {outcome:?}"
    );
}
