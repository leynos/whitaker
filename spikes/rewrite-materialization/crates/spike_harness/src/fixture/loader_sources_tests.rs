//! Unit tests for the authorized `sources` opening path.
//!
//! The race test exercises the seam between inspecting the target entry and
//! opening it, so a swap of the inspected directory is rejected without
//! relying on timing.

use std::{fs, path::Path};

use camino::Utf8PathBuf;
use cap_std::{ambient_authority, fs_utf8::Dir};

use super::*;

/// Return a UTF-8 path for `path`.
fn utf8(path: &Path) -> Utf8PathBuf {
    Utf8PathBuf::from_path_buf(path.to_path_buf()).expect("the test path must be UTF-8")
}

/// Create a `SourceTarget` for `name` under `root`.
fn target(root: &Utf8Path, name: &str) -> SourceTarget {
    SourceTarget {
        root: root.to_path_buf(),
        name: String::from(name),
        path: root.join(name),
    }
}

/// Open the authorized root directory capability for `root`.
fn root_dir(root: &Utf8Path) -> Dir {
    Dir::open_ambient_dir(root, ambient_authority()).expect("the root must open")
}

#[cfg(unix)]
#[test]
fn a_target_swapped_after_inspection_is_refused() {
    use std::os::unix::fs::symlink;
    let workspace = tempfile::tempdir().expect("a temporary directory must be creatable");
    let root = utf8(workspace.path());
    let inside = root.join("inside-fixture");
    let outside = root.join("outside-fixture");
    fs::create_dir_all(inside.join("before/src")).expect("the inside tree must be creatable");
    fs::create_dir_all(outside.join("before/src")).expect("the outside tree must be creatable");
    let target_entry = target(&root, "inside-fixture");
    let dir = root_dir(&root);
    let inspected = inspect_target(&dir, &target_entry, "requested")
        .expect("the inspected entry must be a directory");
    fs::remove_dir_all(&inside).expect("the inspected directory must be removable");
    symlink(&outside, &inside).expect("the swap symlink must be creatable");
    let violation = open_inspected(&dir, &target_entry, &inspected, "requested")
        .expect_err("a directory swapped after inspection must be refused");
    assert!(
        violation
            .to_string()
            .contains("changed while it was being opened")
            || violation
                .to_string()
                .contains("led outside of the filesystem"),
        "the refusal must report the swap, got {violation}"
    );
}

#[cfg(unix)]
#[test]
fn a_directory_replaced_after_inspection_is_refused() {
    let workspace = tempfile::tempdir().expect("a temporary directory must be creatable");
    let root = utf8(workspace.path());
    let inside = root.join("inside-fixture");
    let replacement = root.join("replacement-fixture");
    fs::create_dir_all(inside.join("before/src")).expect("the inside tree must be creatable");
    fs::create_dir_all(replacement.join("before/src"))
        .expect("the replacement tree must be creatable");
    let target_entry = target(&root, "inside-fixture");
    let dir = root_dir(&root);
    let inspected = inspect_target(&dir, &target_entry, "requested")
        .expect("the inspected entry must be a directory");
    fs::remove_dir_all(&inside).expect("the inspected directory must be removable");
    fs::rename(&replacement, &inside).expect("the replacement directory must be movable");
    let violation = open_inspected(&dir, &target_entry, &inspected, "requested")
        .expect_err("a directory replaced after inspection must be refused");
    assert!(
        violation
            .to_string()
            .contains("changed while it was being opened"),
        "the refusal must report the replacement, got {violation}"
    );
}
