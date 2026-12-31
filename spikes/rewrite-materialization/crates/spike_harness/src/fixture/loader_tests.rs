//! Unit tests for the `loader` module.
//!
//! Split out of the module file to keep both within the repository's file-size
//! budget; the tests exercise the same `super::` items as before.

use std::{fs, path::Path};

use super::*;

/// Return the `before/Cargo.toml` text with empty dependency tables for tests.
fn cargo_manifest() -> String { String::from("[package]\nname = \"own001\"\n") }

/// Build a temporary corpus holding one fixture with `before/` and
/// `after/` trees.
fn corpus() -> tempfile::TempDir {
    let root = tempfile::tempdir().expect("a temporary directory must be creatable");
    let fixture = root.path().join("own001-clone-only-borrow");
    fs::create_dir_all(fixture.join("before/src")).expect("the tree must be creatable");
    fs::create_dir_all(fixture.join("after/src")).expect("the tree must be creatable");
    let source = "fn main() {}\n";
    let cargo = cargo_manifest();
    fs::write(fixture.join("before/src/lib.rs"), source).expect("the file must be writable");
    fs::write(fixture.join("after/src/lib.rs"), source).expect("the file must be writable");
    fs::write(fixture.join("before/Cargo.toml"), &cargo).expect("the manifest must be writable");
    fs::write(fixture.join("after/Cargo.toml"), &cargo).expect("the manifest must be writable");
    let digest = Sha256Digest::of_bytes(source.as_bytes());
    let cargo_digest = Sha256Digest::of_bytes(cargo.as_bytes());
    fs::write(
        fixture.join("manifest.toml"),
        format!(
            concat!(
                "fixture = \"own001-clone-only-borrow\"\n",
                "compiler_identity = \"57d06900f\"\n",
                "line_endings = \"lf\"\n",
                "\ncaptures = []\n",
                "\n[recipe]\n",
                "kind = \"ownership.clone_only_used_by_borrow\"\n",
                "version = 1\n",
                "confidence = \"review_required\"\n",
                "checker_requirement = \"nll\"\n",
                "may_change = [\"allocation\"]\n",
                "signature_change = \"none\"\n",
                "\n[files]\n",
                "\"Cargo.toml\" = \"{cargo_digest}\"\n",
                "\"src/lib.rs\" = \"{digest}\"\n",
                "\n[expect]\n",
                "kind = \"success\"\n",
                "edits = []\n",
                "\n[[expect.compiles]]\n",
                "profile = \"nll\"\n",
                "side = \"before\"\n",
                "outcome = \"accepted\"\n",
                "\n[[expect.compiles]]\n",
                "profile = \"polonius-next\"\n",
                "side = \"before\"\n",
                "outcome = \"accepted\"\n",
                "\n[[expect.compiles]]\n",
                "profile = \"nll\"\n",
                "side = \"after\"\n",
                "outcome = \"accepted\"\n",
                "\n[[expect.compiles]]\n",
                "profile = \"polonius-next\"\n",
                "side = \"after\"\n",
                "outcome = \"accepted\"\n",
            ),
            digest = digest,
            cargo_digest = cargo_digest
        ),
    )
    .expect("the manifest must be writable");
    root
}

fn root_of(directory: &tempfile::TempDir) -> Utf8PathBuf { root_of_dir(directory.path()) }

fn root_of_dir(path: &Path) -> Utf8PathBuf {
    Utf8PathBuf::from_path_buf(path.to_path_buf()).expect("the temporary path must be UTF-8")
}

#[test]
fn a_fixture_tree_is_read_into_a_source_map() {
    let directory = corpus();
    let root = root_of(&directory);
    let loaded = load_fixture(&root, "own001-clone-only-borrow").expect("the fixture must load");
    assert_eq!(
        loaded.before.len(),
        2,
        "both the source and the manifest must be read"
    );
    assert!(
        loaded
            .before
            .contains_key(&WorkspaceRelativePath::new("src/lib.rs").expect("valid")),
        "the source must be keyed by its workspace-relative path"
    );
    assert!(loaded.after.is_some(), "the after tree must be read");
}

#[test]
fn a_manifest_declaring_a_missing_file_is_refused() {
    let directory = corpus();
    let root = root_of(&directory);
    let manifest_path = root.join("own001-clone-only-borrow/manifest.toml");
    let text = fs::read_to_string(&manifest_path).expect("the manifest must be readable");
    fs::write(
        &manifest_path,
        text.replace("\"src/lib.rs\"", "\"src/missing.rs\""),
    )
    .expect("the manifest must be writable");
    let violation = load_fixture(&root, "own001-clone-only-borrow")
        .expect_err("a declared missing file must be refused");
    assert!(
        violation.to_string().contains("src/missing.rs"),
        "the refusal must name the path, got {violation}"
    );
}

#[test]
fn a_fixture_without_an_after_tree_still_loads() {
    let directory = corpus();
    let root = root_of(&directory);
    fs::remove_dir_all(root.join("own001-clone-only-borrow/after"))
        .expect("the after tree must be removable");
    let loaded = load_fixture(&root, "own001-clone-only-borrow")
        .expect("a rejection fixture need not have an after tree");
    assert!(loaded.after.is_none(), "the after tree must be absent");
}

#[test]
fn the_corpus_lists_only_directories_with_a_manifest() {
    let directory = corpus();
    let root = root_of(&directory);
    fs::create_dir_all(root.join("shared")).expect("a support directory must be creatable");
    let corpus = load_corpus(&root).expect("the corpus must load");
    assert_eq!(
        corpus.fixtures.len(),
        1,
        "a directory without a manifest is not a fixture"
    );
    assert_eq!(
        corpus.success_fixtures(),
        ["own001-clone-only-borrow"],
        "the success fixture must be listed"
    );
}

#[test]
fn the_sides_name_their_directories() {
    assert_eq!(Side::Before.directory(), "before", "before");
    assert_eq!(Side::After.directory(), "after", "after");
}

#[test]
fn an_empty_corpus_is_refused() {
    let directory = tempfile::tempdir().expect("a temporary directory must be creatable");
    let root = root_of(&directory);
    let violation = load_corpus(&root).expect_err("an empty corpus must be refused");
    assert_eq!(
        violation.diagnostic_key(),
        "spike.harness.fixture.inconsistent",
        "an empty corpus must be reported as an inconsistent fixture corpus"
    );
    assert!(
        violation.to_string().contains("no fixture directories"),
        "the refusal must say the corpus is empty, got {violation}"
    );
}

#[rstest::rstest]
#[case::traversing("../outside")]
#[case::mismatched("another-fixture")]
fn a_fixture_identifier_must_match_its_directory(#[case] identifier: &str) {
    let directory = corpus();
    let root = root_of(&directory);
    let manifest_path = root.join("own001-clone-only-borrow/manifest.toml");
    let text = fs::read_to_string(&manifest_path).expect("the manifest must be readable");
    fs::write(
        &manifest_path,
        text.replace(
            "fixture = \"own001-clone-only-borrow\"",
            &format!("fixture = \"{identifier}\""),
        ),
    )
    .expect("the manifest must be writable");
    let violation = load_fixture(&root, "own001-clone-only-borrow")
        .expect_err("an identifier that does not match its directory must be refused");
    assert!(
        violation.to_string().contains("fixture identifier")
            && violation.to_string().contains(identifier),
        "the refusal must name the identifier rule and `{identifier}`, got {violation}"
    );
}

#[test]
fn a_traversing_identifier_is_refused_and_keeps_a_sentinel_outside_the_run() {
    let parent = tempfile::tempdir().expect("a temporary directory must be creatable");
    let run_root = parent.path().join("corpus");
    fs::create_dir_all(run_root.join("own001-clone-only-borrow"))
        .expect("the fixture directory must be creatable");
    let fixture = run_root.join("own001-clone-only-borrow");
    fs::create_dir_all(fixture.join("before/src")).expect("the tree must be creatable");
    fs::write(fixture.join("before/src/lib.rs"), "fn main() {}\n")
        .expect("the source must be writable");
    fs::write(
        fixture.join("before/Cargo.toml"),
        "[package]\nname = \"own001\"\n",
    )
    .expect("the manifest must be writable");
    let traversal = "../outside";
    fs::write(
        fixture.join("manifest.toml"),
        format!(
            concat!(
                "fixture = \"{traversal}\"\n",
                "compiler_identity = \"57d06900f\"\n",
                "line_endings = \"lf\"\n\ncaptures = []\n",
                "\n[recipe]\nkind = \"ownership.clone_only_used_by_borrow\"\n",
                "version = 1\nconfidence = \"review_required\"\n",
                "checker_requirement = \"nll\"\nmay_change = [\"allocation\"]\n",
                "signature_change = \"none\"\n\n[files]\n",
                "\"src/lib.rs\" = \"{digest}\"\n",
                "\n[expect]\nkind = \"success\"\nedits = []\n",
                "\n[[expect.compiles]]\nprofile = \"nll\"\nside = \"before\"\n",
                "outcome = \"accepted\"\n\n[[expect.compiles]]\n",
                "profile = \"polonius-next\"\nside = \"before\"\noutcome = \"accepted\"\n",
                "\n[[expect.compiles]]\nprofile = \"nll\"\nside = \"after\"\n",
                "outcome = \"accepted\"\n\n[[expect.compiles]]\n",
                "profile = \"polonius-next\"\nside = \"after\"\noutcome = \"accepted\"\n",
            ),
            traversal = traversal,
            digest = Sha256Digest::of_bytes(b"fn main() {}\n")
        ),
    )
    .expect("the manifest must be writable");
    let sentinel = parent.path().join("outside");
    fs::create_dir_all(&sentinel).expect("the sentinel directory must be creatable");
    let keep = sentinel.join("keep.txt");
    fs::write(&keep, "sentinel").expect("the sentinel must be writable");
    let root = root_of_dir(&run_root);
    let violation = load_fixture(&root, "own001-clone-only-borrow")
        .expect_err("a traversing identifier must be refused");
    assert!(
        violation.to_string().contains("safe component"),
        "the refusal must name the identifier rule, got {violation}"
    );
    assert_eq!(
        fs::read_to_string(&keep).expect("the sentinel must remain readable"),
        "sentinel",
        "the sentinel outside the run directory must be untouched"
    );
}

#[rstest::rstest]
#[case::build_script("build.rs", "fn main() {}\n", "build.rs")]
#[case::rust_module("src/extra.rs", "pub fn extra() {}\n", "src/extra.rs")]
fn an_undeclared_fixture_file_is_refused(
    #[case] added: &str,
    #[case] contents: &str,
    #[case] expected_path: &str,
) {
    let directory = corpus();
    let root = root_of(&directory);
    let path = root.join("own001-clone-only-borrow/before").join(added);
    fs::write(&path, contents).expect("the undeclared file must be writable");
    let violation = load_fixture(&root, "own001-clone-only-borrow")
        .expect_err("an undeclared fixture file must be refused");
    assert!(
        violation.to_string().contains(expected_path)
            && violation.to_string().contains("not declared"),
        "the refusal must name the undeclared file `{expected_path}`, got {violation}"
    );
}

#[cfg(unix)]
#[rstest::rstest]
#[case::file_symlink("src/link.rs")]
#[case::directory_symlink("escape")]
fn symlinks_pointing_outside_the_source_tree_are_refused(#[case] name: &str) {
    use std::os::unix::fs::symlink;
    let outside = tempfile::tempdir().expect("a temporary directory must be creatable");
    let outside_src = outside.path().join("src");
    fs::create_dir_all(&outside_src).expect("the outside directory must be creatable");
    let secret = outside_src.join("secret.rs");
    fs::write(&secret, "pub fn secret() {}\n").expect("the outside file must be writable");
    let directory = corpus();
    let root = root_of(&directory);
    let before = root.join("own001-clone-only-borrow/before");
    let target = if name.to_ascii_lowercase().ends_with(".rs") {
        &secret
    } else {
        &outside_src
    };
    symlink(target, before.join(name)).expect("the symlink must be creatable");
    let violation = load_fixture(&root, "own001-clone-only-borrow")
        .expect_err("a symlink pointing outside the tree must be refused");
    assert!(
        violation.to_string().contains("symbolic link"),
        "the refusal must name the symbolic link, got {violation}"
    );
}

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
