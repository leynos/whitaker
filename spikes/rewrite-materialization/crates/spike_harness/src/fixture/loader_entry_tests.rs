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

/// Build a temporary workspace root and an open capability for it.
fn workspace_root() -> (tempfile::TempDir, Utf8PathBuf, Dir) {
    let workspace = tempfile::tempdir().expect("a temporary directory must be creatable");
    let root = utf8(workspace.path());
    let parent = Dir::open_ambient_dir(&root, ambient_authority()).expect("the root must open");
    (workspace, root, parent)
}

/// Assert that opening `name` beneath `parent` refuses a symbolic link.
#[cfg(unix)]
fn assert_open_refuses_symlink(parent: &Dir, name: &str) {
    let refusal = open_entry_directory(parent, name).expect_err("a symlink must be refused");
    assert!(
        matches!(refusal, EntryOpenError::Symlink),
        "the refusal must report the symbolic link"
    );
}

#[cfg(unix)]
#[rstest::rstest]
#[case::sibling("target", "link")]
#[case::self_loop("loop", "loop")]
fn a_symlinked_entry_present_at_open_is_refused(#[case] target: &str, #[case] name: &str) {
    use std::os::unix::fs::symlink;
    let (_workspace, root, parent) = workspace_root();
    if target != name {
        fs::create_dir_all(root.join(target)).expect("the target must be creatable");
    }
    symlink(target, root.join(name)).expect("the symlink must be creatable");
    assert_open_refuses_symlink(&parent, name);
}

#[cfg(unix)]
#[test]
fn a_regular_file_reader_refuses_a_symlink() {
    use std::os::unix::fs::symlink;
    let (_workspace, root, parent) = workspace_root();
    fs::write(root.join("real.rs"), "fn main() {}\n").expect("the target must be writable");
    symlink("real.rs", root.join("link.rs")).expect("the symlink must be creatable");
    let refusal = read_regular_file(&parent, "link.rs")
        .expect_err("a symlink named like a fixture file must be refused");
    assert!(
        matches!(refusal, EntryOpenError::Symlink),
        "the refusal must report the symbolic link"
    );
}

#[test]
fn a_missing_side_entry_is_reported_as_missing() {
    let (_workspace, _root, parent) = workspace_root();
    let refusal =
        open_entry_directory(&parent, "absent").expect_err("a missing entry must be missing");
    assert!(
        matches!(refusal, EntryOpenError::Missing(_)),
        "the refusal must report the missing entry"
    );
}

#[cfg(unix)]
#[test]
fn a_symlink_open_is_refused_without_following_and_replacing_it_does_not_help() {
    use std::os::unix::fs::symlink;
    let (_workspace, root, parent) = workspace_root();
    let real = root.join("real");
    let name = root.join("inside");
    fs::create_dir_all(&real).expect("the target directory must be creatable");
    symlink("real", &name).expect("the symlink must be creatable");
    let refusal = open_entry_candidate(&parent, "inside")
        .expect_err("opening a name that is a symlink must be refused, not followed");
    assert!(
        matches!(refusal, EntryOpenError::Symlink),
        "the refusal must report the symbolic link"
    );
    fs::remove_file(&name).expect("the symlink must be removable");
    fs::rename(&real, &name).expect("the target must be movable into the checked name");
    let opened = open_entry_candidate(&parent, "inside").expect("the real directory must open");
    verify_entry_name(&parent, "inside", &opened)
        .expect("the real directory must verify against its own name");
}

#[cfg(unix)]
#[test]
fn a_regular_file_reader_refuses_a_fifo_without_blocking() {
    let (_workspace, root, parent) = workspace_root();
    let fifo = root.join("Cargo.toml");
    let status = std::process::Command::new("mkfifo")
        .arg(fifo.as_std_path())
        .status()
        .expect("mkfifo must be runnable");
    assert!(status.success(), "mkfifo must create the FIFO");
    let refusal = read_regular_file(&parent, "Cargo.toml")
        .expect_err("a FIFO named like a fixture file must be refused");
    assert!(
        matches!(refusal, EntryOpenError::NotRegularFile),
        "the refusal must report a non-regular file"
    );
}

#[cfg(unix)]
#[test]
fn a_symlink_followed_by_a_fallback_resolver_is_refused_by_the_post_open_check() {
    use std::os::unix::fs::symlink;
    let (_workspace, root, parent) = workspace_root();
    let real_dir = root.join("real-dir");
    fs::create_dir_all(&real_dir).expect("the target directory must be creatable");
    fs::write(real_dir.join("real.rs"), "fn main() {}\n")
        .expect("the target file must be writable");
    symlink("real-dir", root.join("link-dir")).expect("the directory symlink must be creatable");
    symlink("real-dir/real.rs", root.join("link.rs")).expect("the file symlink must be creatable");
    // Simulate the manual resolver following the symlinks: the opened handles
    // are the targets, and the post-open checks must still refuse the links.
    let followed_dir = parent
        .open_dir("link-dir")
        .expect("open_dir follows a directory symlink");
    let dir_metadata = followed_dir
        .dir_metadata()
        .expect("the followed directory must have metadata");
    let dir_refusal = require_same_entry(&parent, "link-dir", &dir_metadata)
        .expect_err("a followed directory symlink must be refused");
    assert!(
        matches!(dir_refusal, EntryOpenError::Symlink),
        "the refusal must report the symbolic link"
    );
    let followed_file = parent.open("link.rs").expect("open follows a file symlink");
    let file_metadata = followed_file
        .metadata()
        .expect("the followed file must have metadata");
    let file_refusal = require_same_file(&parent, "link.rs", &file_metadata)
        .expect_err("a followed file symlink must be refused");
    assert!(
        matches!(file_refusal, EntryOpenError::Symlink),
        "the refusal must report the symbolic link"
    );
}
