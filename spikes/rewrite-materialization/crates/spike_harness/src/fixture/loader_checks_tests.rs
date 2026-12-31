//! Unit tests for the fixture dependency and edition checks.
//!
//! Split from `loader_tests.rs` so both test files stay within the repository's
//! file-size budget.

use std::fs;

use camino::Utf8PathBuf;
use spike_contract::Sha256Digest;

use super::*;
use crate::fixture::loader::{
    LoadedFixtureTree,
    load_fixture,
    tests::{cargo_manifest, corpus, root_of, root_of_dir},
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

/// Copy the standard test fixture into `root`.
fn copy_corpus_fixture(root: &camino::Utf8Path) {
    let source = corpus();
    let source_root = root_of(&source);
    let fixture = source_root.join("own001-clone-only-borrow");
    let target = root.join("own001-clone-only-borrow");
    fs::create_dir_all(target.join("before/src")).expect("the tree must be creatable");
    fs::create_dir_all(target.join("after/src")).expect("the tree must be creatable");
    for relative in [
        "before/Cargo.toml",
        "after/Cargo.toml",
        "before/src/lib.rs",
        "after/src/lib.rs",
        "manifest.toml",
    ] {
        fs::copy(fixture.join(relative), target.join(relative))
            .expect("the fixture file must be copyable");
    }
}

/// Insert a `sources` key into the test fixture's manifest.
fn set_sources(root: &camino::Utf8Path, sources: &str) {
    let manifest_path = root.join("own001-clone-only-borrow/manifest.toml");
    let text = fs::read_to_string(&manifest_path).expect("the manifest must be readable");
    let marker = "line_endings = \"lf\"\n";
    let updated = text.replace(marker, &format!("{marker}sources = \"{sources}\"\n"));
    fs::write(&manifest_path, updated).expect("the manifest must be writable");
}

#[test]
fn an_outside_fixture_shaped_sources_target_is_refused() {
    let outer = tempfile::tempdir().expect("an outer temporary directory must be creatable");
    let root = root_of_dir(&outer.path().join("corpus"));
    copy_corpus_fixture(&root);
    let outside = outer.path().join("outside-fixture");
    fs::create_dir_all(outside.join("before/src")).expect("the target tree must be creatable");
    fs::write(outside.join("before/src/lib.rs"), "fn main() {}\n")
        .expect("the target source must be writable");
    let outside_manifest =
        "fixture = \"outside-fixture\"\ncompiler_identity = \"57d06900f\"\nline_endings = \"lf\"\n";
    fs::write(
        outside.join("manifest.toml"),
        format!("{outside_manifest}\ncaptures = []\n"),
    )
    .expect("the outside manifest must be writable");
    set_sources(&root, "../../outside-fixture");
    let violation = load_fixture(&root, "own001-clone-only-borrow")
        .expect_err("a fixture-shaped target outside the authorized roots must be refused");
    assert!(
        violation.to_string().contains("`sources`")
            && violation
                .to_string()
                .contains("not an authorized fixture directory"),
        "the refusal must name the sources target, got {violation}"
    );
}

#[test]
fn an_unauthorized_sources_target_is_refused() {
    let directory = corpus();
    let root = root_of(&directory);
    let outside = root.join("outside");
    fs::create_dir_all(outside.join("before/src")).expect("the target tree must be creatable");
    fs::write(outside.join("before/src/lib.rs"), "fn main() {}\n")
        .expect("the target source must be writable");
    set_sources(&root, "../outside");
    let violation = load_fixture(&root, "own001-clone-only-borrow")
        .expect_err("a sources target without a fixture manifest must be refused");
    assert!(
        violation.to_string().contains("`sources`")
            && violation
                .to_string()
                .contains("not an authorized fixture directory"),
        "the refusal must name the sources target, got {violation}"
    );
}

#[test]
fn a_cross_root_sources_target_in_the_primary_fixtures_is_permitted() {
    let data_root = Utf8PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../spike_cli/tests/data");
    let loaded = load_fixture(&data_root, "own001-stale-snippet")
        .expect("the rejection fixture's reuse of the primary fixture must be permitted");
    assert!(
        loaded.before.contains_key(
            &spike_contract::WorkspaceRelativePath::new("src/lib.rs")
                .expect("src/lib.rs is a valid workspace path")
        ),
        "the permitted cross-root fixture must load its reused source file"
    );
}
