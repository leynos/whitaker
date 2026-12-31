//! Enforce that the spike stays outside Whitaker's workspace and graph.
//!
//! REQ-ISOLATION requires the spike to be a standalone workspace: the root
//! `Cargo.toml` must neither list it as a member nor exclude it, so no root
//! package build pulls the spike into Whitaker's dependency graph.

use std::path::PathBuf;

use toml::Value;

/// The spike's workspace root, found by walking up to the directory that holds
/// `fixtures/`.
fn spike_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .find(|candidate| candidate.join("fixtures").is_dir())
        .unwrap_or_else(|| panic!("no ancestor of the package holds a `fixtures/` directory"))
        .to_path_buf()
}

/// The repository root, found by walking up to the directory that holds both
/// a `Cargo.toml` and a `spikes/` directory.
fn repository_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .find(|candidate| {
            candidate.join("Cargo.toml").is_file() && candidate.join("spikes").is_dir()
        })
        .unwrap_or_else(|| panic!("no ancestor of the package is the repository root"))
        .to_path_buf()
}

#[test]
fn the_workspace_members_are_the_crate_glob() {
    let text = std::fs::read_to_string(spike_root().join("Cargo.toml"))
        .expect("the spike manifest must be readable");
    let manifest: Value = toml::from_str(&text).expect("the spike manifest must parse");
    let members = manifest
        .get("workspace")
        .and_then(|workspace| workspace.get("members"))
        .and_then(Value::as_array)
        .expect("the spike manifest must declare members");
    let member_names: Vec<&str> = members.iter().filter_map(Value::as_str).collect();
    assert_eq!(
        member_names,
        ["crates/*"],
        "fixture packages must stay outside the member glob so their own `[workspace]` tables do \
         not conflict with the spike's"
    );
}

#[test]
fn the_root_workspace_does_not_list_the_spike() {
    // REQ-ISOLATION's other half. A root `members` entry would pull the spike
    // into Whitaker's own build and dependency graph.
    let root = repository_root().join("Cargo.toml");
    let text = std::fs::read_to_string(&root)
        .unwrap_or_else(|error| panic!("cannot read `{}`: {error}", root.display()));
    let manifest: Value = toml::from_str(&text).expect("the root manifest must parse");
    let members = manifest
        .get("workspace")
        .and_then(|workspace| workspace.get("members"))
        .and_then(Value::as_array)
        .expect("the root manifest must declare members");
    let listed: Vec<&str> = members.iter().filter_map(Value::as_str).collect();
    assert!(
        !listed.iter().any(|member| member.contains("spike")),
        "the root workspace must not list the spike, got {listed:?}"
    );
    let exclude = manifest
        .get("workspace")
        .and_then(|workspace| workspace.get("exclude"))
        .and_then(Value::as_array)
        .map(|entries| {
            entries
                .iter()
                .filter_map(Value::as_str)
                .collect::<Vec<&str>>()
        })
        .unwrap_or_default();
    assert!(
        !exclude.iter().any(|member| member.contains("spike")),
        "the spike is neither a member nor an exclusion of the root workspace"
    );
}
