//! Unit tests for platform filesystem identity comparisons.
//!
//! The loader must reject a replacement that has the same kind and size as
//! the opened entry, so the tests check that distinct directories and distinct
//! equal-length files never compare equal and that one entry compares equal to
//! its own capability and standard-library metadata.

use std::fs;

use camino::Utf8PathBuf;
use cap_std::{ambient_authority, fs_utf8::Dir};

use super::EntryIdentity;

/// The first of two fixture files of identical length.
const FIRST: &str = "fn a() {}\n";
/// The second of two fixture files of identical length.
const SECOND: &str = "fn b() {}\n";

/// Return a UTF-8 path for a temporary workspace root.
fn workspace_root() -> (tempfile::TempDir, Utf8PathBuf, Dir) {
    let workspace = tempfile::tempdir().expect("a temporary directory must be creatable");
    let root = Utf8PathBuf::from_path_buf(workspace.path().to_path_buf())
        .expect("the test path must be UTF-8");
    let parent = Dir::open_ambient_dir(&root, ambient_authority()).expect("the root must open");
    (workspace, root, parent)
}

#[test]
fn distinct_equal_length_files_do_not_compare_equal() {
    let (_workspace, root, parent) = workspace_root();
    assert_eq!(
        FIRST.len(),
        SECOND.len(),
        "the two fixture files must have the same length"
    );
    fs::write(root.join("first.rs"), FIRST).expect("the first file must be writable");
    fs::write(root.join("second.rs"), SECOND).expect("the second file must be writable");
    let first = parent
        .symlink_metadata("first.rs")
        .expect("the first file must have metadata");
    let second = parent
        .symlink_metadata("second.rs")
        .expect("the second file must have metadata");
    assert!(
        !EntryIdentity::same_cap(&first, &second),
        "two distinct equal-length files must not compare equal"
    );
}

#[test]
fn distinct_directories_do_not_compare_equal() {
    let (_workspace, root, parent) = workspace_root();
    fs::create_dir_all(root.join("first")).expect("the first directory must be creatable");
    fs::create_dir_all(root.join("second")).expect("the second directory must be creatable");
    let first = parent
        .symlink_metadata("first")
        .expect("the first directory must have metadata");
    let second = parent
        .symlink_metadata("second")
        .expect("the second directory must have metadata");
    assert!(
        !EntryIdentity::same_cap(&first, &second),
        "two distinct directories must not compare equal"
    );
}

#[test]
fn an_entry_matches_its_own_capability_and_standard_metadata() {
    let (_workspace, root, parent) = workspace_root();
    fs::write(root.join("entry.rs"), "fn main() {}\n").expect("the entry must be writable");
    let cap_metadata = parent
        .symlink_metadata("entry.rs")
        .expect("the entry must have capability metadata");
    let std_metadata =
        fs::symlink_metadata(root.join("entry.rs")).expect("the entry must have standard metadata");
    let identity = EntryIdentity::of_cap(&cap_metadata);
    assert!(
        identity.is_available(),
        "the supported platform must expose an entry identity"
    );
    assert!(
        identity.matches_cap(&cap_metadata),
        "the identity must match the metadata it came from"
    );
    assert!(
        identity.matches_std(&std_metadata),
        "the identity must match the standard-library metadata of the same entry"
    );
}

#[test]
fn different_entries_do_not_match_the_same_identity() {
    let (_workspace, root, parent) = workspace_root();
    fs::write(root.join("first.rs"), "fn a() {}\n").expect("the first file must be writable");
    fs::write(root.join("second.rs"), "fn b() {}\n").expect("the second file must be writable");
    let first = parent
        .symlink_metadata("first.rs")
        .expect("the first file must have metadata");
    let second = parent
        .symlink_metadata("second.rs")
        .expect("the second file must have metadata");
    let identity = EntryIdentity::of_cap(&first);
    assert!(
        identity.is_available(),
        "the supported platform must expose an entry identity"
    );
    assert!(
        !identity.matches_cap(&second),
        "one entry's identity must not match another entry"
    );
}
