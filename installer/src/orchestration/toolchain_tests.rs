//! Tests for how an installer release picks its toolchain.

use camino::Utf8Path;

use super::resolve_toolchain;
use crate::clippy_snapshot::embedded_manifest;

/// A clone of the default branch pinning a different nightly must not matter.
#[test]
fn default_channel_is_the_embedded_snapshot_toolchain_not_the_clone() {
    let clone = tempfile::tempdir().expect("temporary clone directory");
    std::fs::write(
        clone.path().join("rust-toolchain.toml"),
        "[toolchain]\nchannel = \"nightly-2099-01-01\"\n",
    )
    .expect("write the clone's rust-toolchain.toml");
    let root = Utf8Path::from_path(clone.path()).expect("UTF-8 temporary directory");

    let toolchain = resolve_toolchain(root, None).expect("toolchain should resolve");

    let embedded = embedded_manifest().expect("embedded manifest parses");
    assert_eq!(toolchain.channel(), embedded.toolchain);
    assert_ne!(toolchain.channel(), "nightly-2099-01-01");
}

/// A clone with no `rust-toolchain.toml` at all is no obstacle either.
#[test]
fn default_channel_needs_no_toolchain_file_in_the_clone() {
    let clone = tempfile::tempdir().expect("temporary clone directory");
    let root = Utf8Path::from_path(clone.path()).expect("UTF-8 temporary directory");

    let toolchain = resolve_toolchain(root, None).expect("toolchain should resolve");

    assert_eq!(
        toolchain.channel(),
        embedded_manifest()
            .expect("embedded manifest parses")
            .toolchain
    );
}

/// `--toolchain` still outranks the embedded snapshot.
#[test]
fn explicit_override_wins() {
    let root = Utf8Path::new(".");

    let toolchain =
        resolve_toolchain(root, Some("nightly-2025-09-18")).expect("toolchain should resolve");

    assert_eq!(toolchain.channel(), "nightly-2025-09-18");
}
