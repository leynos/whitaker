//! Unit tests for the `loader` module.
//!
//! Split out of the module file to keep both within the repository's file-size
//! budget; the tests exercise the same `super::` items as before.

use std::{fs, path::Path};

use super::*;

/// Return the `before/Cargo.toml` text with empty dependency tables for tests.
pub(crate) fn cargo_manifest() -> String {
    String::from("[package]\nname = \"own001\"\nedition = \"2024\"\n")
}

/// Build a temporary corpus holding one fixture with `before/` and
/// `after/` trees.
pub(crate) fn corpus() -> tempfile::TempDir {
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

pub(crate) fn root_of(directory: &tempfile::TempDir) -> Utf8PathBuf {
    root_of_dir(directory.path())
}

pub(crate) fn root_of_dir(path: &Path) -> Utf8PathBuf {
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

/// Create a directory outside the corpus holding one source file.
#[cfg(unix)]
fn outside_tree(file: &str) -> tempfile::TempDir {
    let outside = tempfile::tempdir().expect("a temporary directory must be creatable");
    let src = outside.path().join("src");
    fs::create_dir_all(&src).expect("the outside directory must be creatable");
    fs::write(src.join(file), "pub fn secret() {}\n").expect("the outside file must be writable");
    outside
}

#[cfg(unix)]
#[rstest::rstest]
#[case::file_symlink("src/link.rs")]
#[case::directory_symlink("escape")]
fn symlinks_pointing_outside_the_source_tree_are_refused(#[case] name: &str) {
    use std::os::unix::fs::symlink;
    let outside = outside_tree("secret.rs");
    let outside_src = outside.path().join("src");
    let secret = outside_src.join("secret.rs");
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

#[cfg(unix)]
#[rstest::rstest]
#[case::before_root(Side::Before)]
#[case::after_root(Side::After)]
fn a_symlinked_side_root_is_refused(#[case] side: Side) {
    use std::os::unix::fs::symlink;
    let outside = outside_tree("lib.rs");
    let directory = corpus();
    let root = root_of(&directory);
    let side_path = root.join("own001-clone-only-borrow").join(side.directory());
    fs::remove_dir_all(&side_path).expect("the side tree must be removable");
    symlink(outside.path(), &side_path).expect("the symlink must be creatable");
    let violation = load_fixture(&root, "own001-clone-only-borrow")
        .expect_err("a symlinked side root must be refused");
    assert!(
        violation.to_string().contains("symbolic link"),
        "the refusal must name the symbolic link, got {violation}"
    );
}

#[test]
fn a_corpus_replaced_between_fixture_loads_is_refused() {
    let directory = corpus();
    let root = root_of(&directory);
    let corpus_root = open_corpus(&root).expect("the corpus must open");
    let first = load_fixture_in(&corpus_root, &root, "own001-clone-only-borrow")
        .expect("the first fixture must load");
    assert!(
        !first.before.is_empty(),
        "the first fixture must hold source files"
    );
    fs::remove_dir_all(&root).expect("the corpus must be removable");
    fs::create_dir_all(root.join("own002")).expect("the replacement corpus must be creatable");
    let violation = load_fixture_in(&corpus_root, &root, "own002")
        .expect_err("a corpus replaced between fixture loads must be refused");
    assert!(
        violation
            .to_string()
            .contains("changed after it was authorized"),
        "the refusal must report the corpus change, got {violation}"
    );
    assert!(
        corpus_root.dir.dir_metadata().is_ok(),
        "the retained corpus capability must still refer to the authorized root"
    );
}

#[cfg(unix)]
#[test]
fn a_side_root_swapped_to_an_in_directory_symlink_is_refused() {
    use std::os::unix::fs::symlink;

    use crate::fixture::loader_entry::{EntryOpenError, open_entry_candidate, verify_entry_name};
    let directory = corpus();
    let root = root_of(&directory);
    let fixture = root.join("own001-clone-only-borrow");
    let corpus_root = open_corpus(&root).expect("the corpus must open");
    let fixture_dir = open_fixture(&corpus_root.dir, &root, "own001-clone-only-borrow")
        .expect("the fixture must open");
    let opened = open_entry_candidate(&fixture_dir, "before").expect("the side root must open");
    fs::remove_dir_all(fixture.join("before")).expect("the side root must be removable");
    symlink("after", fixture.join("before"))
        .expect("the in-directory relative symlink must be creatable");
    let refusal = verify_entry_name(&fixture_dir, "before", &opened)
        .expect_err("a side root swapped to a symlink must be refused");
    assert!(
        matches!(refusal, EntryOpenError::Symlink),
        "the refusal must report the symbolic link"
    );
}

#[cfg(unix)]
#[test]
fn a_fifo_named_like_a_fixture_file_is_refused_without_blocking() {
    let directory = corpus();
    let root = root_of(&directory);
    let fifo = root.join("own001-clone-only-borrow/before/src/lib.rs");
    fs::remove_file(&fifo).expect("the fixture source must be removable");
    let status = std::process::Command::new("mkfifo")
        .arg(fifo.as_std_path())
        .status()
        .expect("mkfifo must be runnable");
    assert!(status.success(), "mkfifo must create the FIFO");
    let violation = load_fixture(&root, "own001-clone-only-borrow")
        .expect_err("a FIFO named like a fixture file must be refused");
    assert!(
        violation.to_string().contains("regular file"),
        "the refusal must report a non-regular file, got {violation}"
    );
}
