//! Unit tests for the authorized `sources` opening path.
//!
//! The race test exercises the seam between inspecting the target entry and
//! opening it, so a swap of the inspected directory is rejected without
//! relying on timing.

use std::{fs, path::Path};

use camino::Utf8PathBuf;
use cap_std::{ambient_authority, fs_utf8::Dir};

use super::*;
use crate::fixture::loader_tree::{capture_root_identity, verify_root_identity};

/// Return a UTF-8 path for `path`.
fn utf8(path: &Path) -> Utf8PathBuf {
    Utf8PathBuf::from_path_buf(path.to_path_buf()).expect("the test path must be UTF-8")
}

/// Create a `SourceTarget` for `name` under `root`.
fn target(root: &Utf8Path, name: &str) -> SourceTarget {
    let root_dir = Dir::open_ambient_dir(root, ambient_authority()).expect("the root must open");
    SourceTarget {
        root_dir,
        name: String::from(name),
        path: root.join(name),
    }
}

/// Open the authorized root directory capability for `root`.
fn root_dir(root: &Utf8Path) -> Dir {
    Dir::open_ambient_dir(root, ambient_authority()).expect("the root must open")
}

#[cfg(unix)]
#[rstest::rstest]
#[case::symlink_swap(true)]
#[case::directory_replace(false)]
fn a_target_changed_after_inspection_is_refused(#[case] use_symlink: bool) {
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
    if use_symlink {
        symlink(&alternative, &inside).expect("the swap symlink must be creatable");
    } else {
        fs::rename(&alternative, &inside).expect("the replacement directory must be movable");
    }
    let violation = open_inspected(&dir, &target_entry, &inspected, "requested")
        .expect_err("a directory changed after inspection must be refused");
    assert!(
        violation
            .to_string()
            .contains("changed while it was being opened")
            || violation
                .to_string()
                .contains("led outside of the filesystem"),
        "the refusal must report the change, got {violation}"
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
    let identity = capture_root_identity(&primary).expect("the root identity must be captured");
    let authorized = open_authorized_root(&primary, &identity).expect("the primary root must open");
    fs::remove_dir_all(&primary).expect("the authorized root must be removable");
    symlink(&outside, &primary).expect("the root swap symlink must be creatable");
    let violation = verify_root_identity(&authorized, &primary, &identity)
        .expect_err("a root swapped after authorization must be refused");
    assert!(
        violation
            .to_string()
            .contains("changed after it was authorized"),
        "the refusal must report the root change, got {violation}"
    );
    assert!(
        authorized.dir_metadata().is_ok(),
        "the retained capability must still refer to the authorized root"
    );
}

/// Build an outer directory with a `fixtures` root and an `outside` directory.
fn root_workspace() -> (tempfile::TempDir, Utf8PathBuf, Utf8PathBuf) {
    let outer = tempfile::tempdir().expect("an outer directory must be creatable");
    let path = utf8(outer.path());
    let primary = path.join("fixtures");
    let outside = path.join("outside");
    fs::create_dir_all(&primary).expect("the primary root must be creatable");
    fs::create_dir_all(&outside).expect("the outside directory must be creatable");
    (outer, primary, outside)
}

#[cfg(unix)]
#[rstest::rstest]
#[case::before_initial_open(true)]
#[case::before_canonical_selection(false)]
fn a_root_replaced_after_capture_is_refused(#[case] use_symlink: bool) {
    use std::os::unix::fs::symlink;
    let (_outer, primary, outside) = root_workspace();
    let identity = capture_root_identity(&primary).expect("the root identity must be captured");
    fs::remove_dir_all(&primary).expect("the primary root must be removable");
    if use_symlink {
        symlink(&outside, &primary).expect("the swap symlink must be creatable");
        let violation = open_authorized_root(&primary, &identity)
            .expect_err("a root swapped before its initial open must be refused");
        assert!(
            violation
                .to_string()
                .contains("changed after it was authorized"),
            "the refusal must report the authorization change, got {violation}"
        );
    } else {
        fs::create_dir_all(&primary).expect("the replacement root must be creatable");
        let violation = finish_authorized_root(&primary, identity)
            .expect_err("a root replaced before canonical selection must be refused");
        assert!(
            violation
                .to_string()
                .contains("changed after it was authorized"),
            "the refusal must report the authorization change, got {violation}"
        );
    }
}
