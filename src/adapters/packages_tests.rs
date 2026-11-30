//! The translation from Cargo's document to the port's facts.

use camino::Utf8Path;
use tempfile::TempDir;

use super::{CargoMetadataQuery, translate};
use crate::ports::{PackageQueryError, WorkspaceQuery, WorkspaceQueryRequest};

/// A minimal `cargo metadata` document with one root package and a member.
///
/// Kept as data rather than a Rust literal so the document can be read and
/// compared as JSON.
const DOCUMENT: &str = include_str!("packages_metadata_fixture.json");

/// Parse the fixture document.
fn metadata() -> cargo_metadata::Metadata {
    serde_json::from_str(DOCUMENT).expect("the fixture document must parse")
}

/// Keep membership, defaults and the root, in Cargo's order.
#[test]
fn the_translation_keeps_cargos_own_answer() {
    let facts = translate(&metadata());

    assert_eq!(facts.workspace_root.as_str(), "/work/app");
    assert_eq!(
        facts
            .members
            .iter()
            .map(|package| package.name.as_str())
            .collect::<Vec<_>>(),
        ["rootpkg", "member_a"],
        "every workspace member must be listed"
    );
    assert_eq!(
        facts
            .default_members
            .iter()
            .map(|package| package.name.as_str())
            .collect::<Vec<_>>(),
        ["member_a"],
        "the default selection must be Cargo's, not a guess"
    );
    let member = facts
        .members
        .iter()
        .find(|package| package.name == "member_a")
        .expect("member_a should be a member");
    assert!(
        member.has_library(),
        "the library target must survive the translation"
    );
    assert!(
        member
            .targets
            .iter()
            .any(|target| target.is_binary() && target.name == "tool"),
        "the binary target and its name must survive the translation"
    );
    assert_eq!(
        member.resolved_features.as_deref(),
        Some(&[][..]),
        "the member's resolved feature set must be Cargo's answer"
    );
    let root = facts
        .members
        .iter()
        .find(|package| package.name == "rootpkg")
        .expect("rootpkg should be a member");
    assert_eq!(
        root.resolved_features.as_deref(),
        Some(&["default".to_owned()][..]),
        "a resolved node's features must be attached to its package"
    );
}

/// Leave features unresolved when the answer has no resolve section.
#[test]
fn a_missing_resolve_section_leaves_features_unresolved() {
    let mut document: serde_json::Value =
        serde_json::from_str(DOCUMENT).expect("the fixture document must parse");
    document
        .as_object_mut()
        .expect("the fixture document is an object")
        .insert("resolve".to_owned(), serde_json::Value::Null);
    let metadata: cargo_metadata::Metadata =
        serde_json::from_value(document).expect("the stripped document must parse");

    let facts = translate(&metadata);

    assert!(
        facts
            .members
            .iter()
            .all(|package| package.resolved_features.is_none()),
        "an answer without a resolve section must not claim a feature set"
    );
}

/// Write a `cargo` stub that prints `body` on stdout, `message` on
/// stderr, and exits with `status`.
///
/// The stub is a POSIX shell script, so it only exists on Unix. The write
/// goes through `cap_std`, which is the repository's policy for filesystem
/// access: a test helper is still code the lint suite compiles.
#[cfg(unix)]
fn stub_cargo(dir: &TempDir, body: &str, message: &str, status: i32) -> CargoMetadataQuery {
    use std::io::Write as _;

    use cap_std::{
        ambient_authority,
        fs::{Dir, Permissions},
    };

    let fs = Dir::open_ambient_dir(dir.path(), ambient_authority())
        .expect("the stub directory must open");
    let mut file = fs.create("cargo").expect("the stub must be created");
    writeln!(
        file,
        "#!/bin/sh\nprintf '%s\\n' \"{message}\" >&2\ncat <<'JSON'\n{body}\nJSON\nexit {status}"
    )
    .expect("the stub must be written");
    drop(file);
    {
        use cap_std::fs::PermissionsExt as _;
        fs.set_permissions("cargo", Permissions::from_mode(0o755))
            .expect("the stub must be executable");
    }
    CargoMetadataQuery {
        cargo: Utf8Path::from_path(&dir.path().join("cargo"))
            .expect("the stub path is UTF-8")
            .to_path_buf(),
    }
}

/// Build the request the adapter tests use.
#[cfg(unix)]
fn request(dir: &TempDir) -> WorkspaceQueryRequest<'_> {
    WorkspaceQueryRequest {
        current_dir: Utf8Path::from_path(dir.path()).expect("the path is UTF-8"),
        manifest_path: None,
        features: &[],
        all_features: false,
        no_default_features: false,
        offline: false,
        locked: false,
        frozen: false,
    }
}

/// Read a workspace through a stub Cargo.
#[cfg(unix)]
#[test]
fn a_real_query_reads_the_stub_answer() {
    let dir = TempDir::new().expect("a temporary directory is available");
    let query = stub_cargo(&dir, DOCUMENT, "", 0);

    let facts = query
        .workspace_facts(&request(&dir))
        .expect("the stub answer parses");

    assert_eq!(
        facts.members.len(),
        2,
        "the adapter must report the workspace it read"
    );
}

/// Keep Cargo's own diagnostic when it rejects the workspace.
#[cfg(unix)]
#[test]
fn a_rejected_workspace_keeps_cargos_diagnostic() {
    let dir = TempDir::new().expect("a temporary directory is available");
    let query = stub_cargo(&dir, "", "  the workspace is not a package  ", 101);

    let error = query
        .workspace_facts(&request(&dir))
        .expect_err("a rejected workspace must be reported");

    let PackageQueryError::Metadata { message } = error else {
        panic!("an exit status from Cargo is a metadata failure, got {error:?}");
    };
    assert_eq!(
        message, "the workspace is not a package",
        "Cargo's diagnostic must be kept and trimmed, not discarded"
    );
}

/// Treat an unstartable Cargo as a spawn failure.
#[test]
fn a_missing_cargo_is_a_spawn_failure() {
    let dir = TempDir::new().expect("a temporary directory is available");
    let query = CargoMetadataQuery {
        cargo: "/nonexistent/cargo".into(),
    };

    let error = query
        .workspace_facts(&request(&dir))
        .expect_err("a missing Cargo must be reported");

    assert!(
        matches!(error, PackageQueryError::Spawn { .. }),
        "an unstartable Cargo is a spawn failure, got {error:?}"
    );
}
