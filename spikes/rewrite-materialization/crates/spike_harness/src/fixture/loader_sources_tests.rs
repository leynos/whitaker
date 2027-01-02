//! Unit tests for the authorized `sources` opening path.
//!
//! The race test exercises the seam between inspecting the target entry and
//! opening it, so a swap of the inspected directory is rejected without
//! relying on timing.

use std::{fs, path::Path};

use camino::Utf8PathBuf;
#[cfg(unix)]
use cap_std::{ambient_authority, fs_utf8::Dir};

use super::*;
#[cfg(unix)]
use crate::fixture::loader_tree::verify_root_identity;
use crate::fixture::loader_tree::{open_corpus, open_fixture};

/// Return a UTF-8 path for `path`.
fn utf8(path: &Path) -> Utf8PathBuf {
    Utf8PathBuf::from_path_buf(path.to_path_buf()).expect("the test path must be UTF-8")
}

/// Create a `SourceTarget` for `name` under `root`.
#[cfg(unix)]
fn target(root: &Utf8Path, name: &str) -> SourceTarget {
    let root_dir = Dir::open_ambient_dir(root, ambient_authority()).expect("the root must open");
    SourceTarget {
        root_dir,
        name: String::from(name),
        path: root.join(name),
    }
}

/// Open the authorized root directory capability for `root`.
#[cfg(unix)]
fn root_dir(root: &Utf8Path) -> Dir {
    Dir::open_ambient_dir(root, ambient_authority()).expect("the root must open")
}

/// How the inspected target is changed before its retained capability is checked.
#[cfg(unix)]
#[derive(Clone, Copy)]
enum TargetChange {
    /// Replace the target with a relative symbolic link to a sibling directory.
    SymlinkSwap,
    /// Move a directory created while the target still existed into its place.
    DirectoryReplace,
    /// Remove the target and recreate a fresh directory at the same path.
    RecreatedDirectory,
}

#[cfg(unix)]
#[rstest::rstest]
#[case::symlink_swap(TargetChange::SymlinkSwap)]
#[case::directory_replace(TargetChange::DirectoryReplace)]
#[case::recreated_directory(TargetChange::RecreatedDirectory)]
fn a_target_changed_after_inspection_is_refused(#[case] change: TargetChange) {
    use std::os::unix::fs::symlink;
    let workspace = tempfile::tempdir().expect("a temporary directory must be creatable");
    let root = utf8(workspace.path());
    let inside = root.join("inside-fixture");
    let alternative = root.join("alternative-fixture");
    fs::create_dir_all(inside.join("before/src")).expect("the inside tree must be creatable");
    fs::create_dir_all(alternative.join("before/src"))
        .expect("the alternative tree must be creatable");
    let target_entry = target(&root, "inside-fixture");
    let dir = root_dir(&root);
    let inspected = inspect_target(&dir, &target_entry, "requested")
        .expect("the inspected entry must be a directory");
    fs::remove_dir_all(&inside).expect("the inspected directory must be removable");
    match change {
        TargetChange::SymlinkSwap => {
            symlink("../alternative-fixture", &inside)
                .expect("the relative swap symlink must be creatable");
        }
        TargetChange::DirectoryReplace => {
            fs::rename(&alternative, &inside).expect("the replacement directory must be movable");
        }
        TargetChange::RecreatedDirectory => {
            fs::create_dir_all(&inside).expect("the recreated directory must be creatable");
        }
    }
    let violation = check_target_entry(
        verify_entry_name(&dir, &target_entry.name, &inspected),
        "requested",
        &target_entry,
    )
    .expect_err("a directory changed after inspection must be refused");
    let expected = match change {
        TargetChange::SymlinkSwap => "symbolic link",
        TargetChange::DirectoryReplace | TargetChange::RecreatedDirectory => {
            "changed while it was being opened"
        }
    };
    assert!(
        violation.to_string().contains(expected),
        "the refusal must report `{expected}`, got {violation}"
    );
}

#[cfg(unix)]
#[test]
fn a_root_swapped_after_authorization_is_refused() {
    use std::os::unix::fs::symlink;
    let outer = tempfile::tempdir().expect("an outer directory must be creatable");
    let outer_path = utf8(outer.path());
    let corpus = outer_path.join("corpus");
    let primary = outer_path.join("fixtures");
    let outside = outer_path.join("outside");
    fs::create_dir_all(&corpus).expect("the corpus must be creatable");
    fs::create_dir_all(&primary).expect("the primary root must be creatable");
    fs::create_dir_all(outside.join("before/src")).expect("the outside tree must be creatable");
    fs::write(outside.join("before/src/lib.rs"), "fn main() {}\n")
        .expect("the outside source must be writable");
    let authorized = open_authorized_root(&primary).expect("the primary root must open");
    fs::remove_dir_all(&primary).expect("the authorized root must be removable");
    symlink(&outside, &primary).expect("the root swap symlink must be creatable");
    let violation = verify_root_identity(&authorized.dir, &primary, &authorized.identity)
        .expect_err("a root swapped after authorization must be refused");
    assert!(
        violation
            .to_string()
            .contains("changed after it was authorized"),
        "the refusal must report the root change, got {violation}"
    );
    assert!(
        authorized.dir.dir_metadata().is_ok(),
        "the retained capability must still refer to the authorized root"
    );
}

/// Build an outer directory with a `fixtures` root and an `outside` directory.
///
/// The replacement directory is created while the primary root still exists so
/// the replacement carries a distinct directory identity on every filesystem.
#[cfg(unix)]
fn root_workspace() -> (tempfile::TempDir, Utf8PathBuf, Utf8PathBuf, Utf8PathBuf) {
    let outer = tempfile::tempdir().expect("an outer directory must be creatable");
    let path = utf8(outer.path());
    let primary = path.join("fixtures");
    let outside = path.join("outside");
    let replacement = path.join("replacement");
    fs::create_dir_all(&primary).expect("the primary root must be creatable");
    fs::create_dir_all(&outside).expect("the outside directory must be creatable");
    fs::create_dir_all(&replacement).expect("the replacement directory must be creatable");
    (outer, primary, outside, replacement)
}

/// How the root directory is replaced after its capability opens.
#[cfg(unix)]
#[derive(Clone, Copy)]
enum RootReplacement {
    /// Replace the root with a symbolic link to an outside directory.
    SymlinkSwap,
    /// Move a directory created while the root still existed into its place.
    PreExistingDirectory,
    /// Remove the root and recreate a fresh directory at the same path.
    RecreatedDirectory,
}

#[cfg(unix)]
#[rstest::rstest]
#[case::symlink_swap(RootReplacement::SymlinkSwap)]
#[case::pre_existing_directory(RootReplacement::PreExistingDirectory)]
#[case::recreated_directory(RootReplacement::RecreatedDirectory)]
fn a_root_replaced_after_open_is_refused(#[case] replacement_kind: RootReplacement) {
    use std::os::unix::fs::symlink;
    let (_outer, primary, outside, replacement) = root_workspace();
    let opened = open_authorized_root(&primary).expect("the primary root must open");
    fs::remove_dir_all(&primary).expect("the primary root must be removable");
    match replacement_kind {
        RootReplacement::SymlinkSwap => {
            symlink(&outside, &primary).expect("the swap symlink must be creatable");
        }
        RootReplacement::PreExistingDirectory => {
            fs::rename(&replacement, &primary)
                .expect("the replacement root must be movable into place");
        }
        RootReplacement::RecreatedDirectory => {
            fs::create_dir_all(&primary).expect("the recreated root must be creatable");
        }
    }
    let violation = finish_authorized_root(&primary, opened)
        .expect_err("a root replaced after its capability opened must be refused");
    assert!(
        violation
            .to_string()
            .contains("changed after it was authorized"),
        "the refusal must report the authorization change, got {violation}"
    );
}

#[test]
fn a_corpus_root_replaced_before_source_resolution_is_refused() {
    let workspace = tempfile::tempdir().expect("a temporary directory must be creatable");
    let corpus = utf8(workspace.path()).join("corpus");
    fs::create_dir_all(corpus.join("requesting"))
        .expect("the requesting fixture must be creatable");
    fs::create_dir_all(corpus.join("target")).expect("the target fixture must be creatable");
    let retained = open_corpus(&corpus).expect("the corpus root must open");
    let _fixture = open_fixture(&retained.dir, &corpus, "requesting")
        .expect("the requesting fixture must open");
    fs::remove_dir_all(&corpus).expect("the corpus root must be removable");
    fs::create_dir_all(corpus.join("requesting"))
        .expect("the replacement corpus must be creatable");
    fs::create_dir_all(corpus.join("target")).expect("the replacement target must be creatable");
    let retained_corpus = RetainedCorpus {
        root: &corpus,
        identity: &retained.identity,
    };
    let violation = open_source_fixture(
        &corpus.join("requesting"),
        &retained_corpus,
        "../target",
        "requesting",
    )
    .expect_err("a corpus root replaced before source resolution must be refused");
    assert!(
        violation
            .to_string()
            .contains("changed while its fixture loaded"),
        "the refusal must report the corpus change, got {violation}"
    );
    assert!(
        retained.dir.dir_metadata().is_ok(),
        "the retained corpus capability must still refer to the authorized root"
    );
}
