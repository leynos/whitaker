//! Unit tests for the fixture dependency and edition checks.
//!
//! Split from `loader_tests.rs` so both test files stay within the repository's
//! file-size budget.

use std::fs;

use spike_contract::Sha256Digest;

use super::*;
use crate::fixture::loader::{
    LoadedFixtureTree,
    load_fixture,
    tests::{cargo_manifest, corpus, root_of},
};

/// Replace `side/Cargo.toml` and its declared digest with `cargo`, then load.
fn load_with_cargo(side: &str, cargo: &str) -> Result<LoadedFixtureTree, HarnessError> {
    let directory = corpus();
    let root = root_of(&directory);
    let fixture = root.join("own001-clone-only-borrow");
    fs::write(fixture.join(side).join("Cargo.toml"), cargo)
        .expect("the Cargo manifest must be writable");
    let manifest_path = fixture.join("manifest.toml");
    let text = fs::read_to_string(&manifest_path).expect("the manifest must be readable");
    let old = cargo_manifest();
    let old_digest = Sha256Digest::of_bytes(old.as_bytes()).to_string();
    let new_digest = Sha256Digest::of_bytes(cargo.as_bytes()).to_string();
    fs::write(&manifest_path, text.replace(&old_digest, &new_digest))
        .expect("the manifest must be writable");
    load_fixture(&root, "own001-clone-only-borrow")
}

#[rstest::rstest]
#[case::dependencies("[dependencies]\nserde = \"1\"\n", "dependencies")]
#[case::path_dependency("[dependencies]\nlocal = { path = \"../outside\" }\n", "dependencies")]
#[case::build_dependencies("[build-dependencies]\ncc = \"1\"\n", "build-dependencies")]
#[case::legacy_dev_dependencies("[dev_dependencies]\nrstest = \"0.18\"\n", "dev_dependencies")]
#[case::legacy_build_dependencies("[build_dependencies]\ncc = \"1\"\n", "build_dependencies")]
#[case::target_dependencies(
    "[target.'cfg(unix)'.dependencies]\nlibc = \"0.2\"\n",
    "target.cfg(unix).dependencies"
)]
#[case::dev_dependencies("[dev-dependencies]\nrstest = \"0.18\"\n", "dev-dependencies")]
fn a_fixture_manifest_with_dependencies_is_refused(
    #[case] extra: &str,
    #[case] expected_table: &str,
) {
    let cargo = format!("{}{}", cargo_manifest(), extra);
    let violation = load_with_cargo("before", &cargo)
        .expect_err("a fixture package with dependencies must be refused");
    assert!(
        violation.to_string().contains(expected_table),
        "the refusal must name `{expected_table}`, got {violation}"
    );
}

#[test]
fn an_after_tree_manifest_with_dependencies_is_refused() {
    let directory = corpus();
    let root = root_of(&directory);
    let after = root.join("own001-clone-only-borrow/after/Cargo.toml");
    let baseline = cargo_manifest();
    fs::write(&after, format!("{baseline}[dependencies]\nserde = \"1\"\n"))
        .expect("the after Cargo manifest must be writable");
    let violation = load_fixture(&root, "own001-clone-only-borrow")
        .expect_err("an after manifest with dependencies must be refused");
    assert!(
        violation.to_string().contains("after/Cargo.toml")
            && violation.to_string().contains("dependencies"),
        "the refusal must name the after manifest, got {violation}"
    );
}

#[rstest::rstest]
#[case::edition_2021("[package]\nname = \"own001\"\nedition = \"2021\"\n", "2021")]
#[case::missing_edition("[package]\nname = \"own001\"\n", "<unset>")]
fn a_fixture_manifest_without_edition_2024_is_refused(
    #[case] cargo: &str,
    #[case] expected_edition: &str,
) {
    let violation = load_with_cargo("before", cargo)
        .expect_err("a fixture package without edition 2024 must be refused");
    assert!(
        violation.to_string().contains("edition")
            && violation.to_string().contains(expected_edition),
        "the refusal must name edition `{expected_edition}`, got {violation}"
    );
}
