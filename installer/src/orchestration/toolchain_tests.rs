//! Tests for how an installer release picks its toolchain.

use camino::Utf8Path;
use cap_std::{ambient_authority, fs::Dir};

use super::channel::{generation_skew_warning, resolve_toolchain};
use crate::clippy_snapshot::embedded_manifest;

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

/// Warn when the clone pins a newer channel than the installer builds with.
#[test]
fn a_clone_on_another_generation_draws_a_warning() {
    let clone = clone_pinning(Some("nightly-2099-01-01"));
    let root = Utf8Path::from_path(clone.path()).expect("UTF-8 temporary directory");

    let warning = generation_skew_warning(root, "nightly-2025-09-18")
        .expect("a differing pin should draw a warning");

    assert!(
        warning.contains("nightly-2099-01-01") && warning.contains("nightly-2025-09-18"),
        "the warning must name both channels, got {warning}"
    );
}

/// Stay silent when the clone and the installer agree or the clone names nothing.
#[test]
fn a_matching_or_absent_pin_draws_no_warning() {
    let same = clone_pinning(Some("nightly-2025-09-18"));
    let none = clone_pinning(None);

    for (label, clone) in [("matching", &same), ("absent", &none)] {
        let root = Utf8Path::from_path(clone.path()).expect("UTF-8 temporary directory");
        assert_eq!(
            generation_skew_warning(root, "nightly-2025-09-18"),
            None,
            "a {label} pin must not warn"
        );
    }
}
