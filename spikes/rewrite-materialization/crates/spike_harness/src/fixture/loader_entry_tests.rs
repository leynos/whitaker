//! Unit tests for capability-relative directory-entry opening.
//!
//! The open is the authoritative inspection, so the tests cover a symbolic
//! link already at the name when the open runs, and a name swapped after the
//! retained capability opened: to a sibling symlink, to itself, to a
//! pre-existing directory, or to a recreated directory. The last case is
//! deterministic because the opened capability keeps the original directory's
//! identity from being reused.

use std::{fs, path::Path};

use camino::Utf8PathBuf;
use cap_std::{ambient_authority, fs_utf8::Dir};

use super::*;

/// Return a UTF-8 path for `path`.
fn utf8(path: &Path) -> Utf8PathBuf {
    Utf8PathBuf::from_path_buf(path.to_path_buf()).expect("the test path must be UTF-8")
}

/// How an opened directory entry's name is changed before verification.
#[cfg(unix)]
#[derive(Clone, Copy)]
enum EntryChange {
    /// Replace the name with a relative symlink to a sibling directory.
    SymlinkSibling,
    /// Replace the name with a relative symlink to itself under another name.
    SymlinkSelf,
    /// Move a directory created while the opened directory existed into place.
    PreExistingDirectory,
    /// Remove the opened name and recreate a fresh directory at the same path.
    RecreatedDirectory,
}

#[cfg(unix)]
#[rstest::rstest]
#[case::symlink_sibling(EntryChange::SymlinkSibling)]
#[case::symlink_self(EntryChange::SymlinkSelf)]
#[case::pre_existing_directory(EntryChange::PreExistingDirectory)]
#[case::recreated_directory(EntryChange::RecreatedDirectory)]
fn an_entry_changed_after_open_is_refused(#[case] change: EntryChange) {
    use std::os::unix::fs::symlink;
    let workspace = tempfile::tempdir().expect("a temporary directory must be creatable");
    let root = utf8(workspace.path());
    let inside = root.join("inside");
    let alternative = root.join("alternative");
    fs::create_dir_all(&inside).expect("the opened directory must be creatable");
    fs::create_dir_all(&alternative).expect("the alternative directory must be creatable");
    let parent = Dir::open_ambient_dir(&root, ambient_authority()).expect("the root must open");
    let opened = open_entry_candidate(&parent, "inside").expect("the entry must open");
    fs::remove_dir_all(&inside).expect("the opened directory must be removable");
    match change {
        EntryChange::SymlinkSibling => {
            symlink("alternative", &inside).expect("the sibling symlink must be creatable");
        }
        EntryChange::SymlinkSelf => {
            fs::create_dir_all(root.join("real")).expect("the real directory must be creatable");
            symlink("inside", &inside).expect("the self symlink must be creatable");
        }
        EntryChange::PreExistingDirectory => {
            fs::rename(&alternative, &inside).expect("the replacement directory must be movable");
        }
        EntryChange::RecreatedDirectory => {
            fs::create_dir_all(&inside).expect("the recreated directory must be creatable");
        }
    }
    let refusal = verify_entry_name(&parent, "inside", &opened)
        .expect_err("an entry changed after its capability opened must be refused");
    let expected = match change {
        EntryChange::SymlinkSibling | EntryChange::SymlinkSelf => {
            matches!(refusal, EntryOpenError::Symlink)
        }
        EntryChange::PreExistingDirectory | EntryChange::RecreatedDirectory => {
            matches!(refusal, EntryOpenError::Changed)
        }
    };
    assert!(expected, "the refusal must report the changed entry");
}

#[cfg(unix)]
#[test]
fn a_symlinked_entry_present_at_open_is_refused() {
    use std::os::unix::fs::symlink;
    let workspace = tempfile::tempdir().expect("a temporary directory must be creatable");
    let root = utf8(workspace.path());
    fs::create_dir_all(root.join("target")).expect("the target must be creatable");
    symlink("target", root.join("link")).expect("the symlink must be creatable");
    let parent = Dir::open_ambient_dir(&root, ambient_authority()).expect("the root must open");
    let refusal = open_entry_directory(&parent, "link")
        .expect_err("a symlink present at open must be refused");
    assert!(
        matches!(refusal, EntryOpenError::Symlink),
        "the refusal must report the symbolic link"
    );
}

#[cfg(unix)]
#[test]
fn a_self_symlink_present_at_open_is_refused() {
    use std::os::unix::fs::symlink;
    let workspace = tempfile::tempdir().expect("a temporary directory must be creatable");
    let root = utf8(workspace.path());
    fs::create_dir_all(&root).expect("the root must exist");
    symlink("loop", root.join("loop")).expect("the self symlink must be creatable");
    let parent = Dir::open_ambient_dir(&root, ambient_authority()).expect("the root must open");
    let refusal =
        open_entry_directory(&parent, "loop").expect_err("a looping symlink must be refused");
    assert!(
        matches!(refusal, EntryOpenError::Symlink),
        "the refusal must report the symbolic link"
    );
}

#[test]
fn a_missing_side_entry_is_reported_as_missing() {
    let workspace = tempfile::tempdir().expect("a temporary directory must be creatable");
    let root = utf8(workspace.path());
    let parent = Dir::open_ambient_dir(&root, ambient_authority()).expect("the root must open");
    let refusal =
        open_entry_directory(&parent, "absent").expect_err("a missing entry must be missing");
    assert!(
        matches!(refusal, EntryOpenError::Missing(_)),
        "the refusal must report the missing entry"
    );
}
