//! Unit tests for directory-entry opening and name verification.
//!
//! The open is the authoritative inspection, so the tests cover a symbolic
//! link already at the name when the open runs, a transient symbolic link that
//! is replaced by its target after the open, and a name swapped after the
//! retained capability opened: to a sibling symlink, to itself, to a
//! pre-existing directory, or to a recreated directory or equal-length file.

use std::{fs, path::Path};

use camino::Utf8PathBuf;
use cap_std::{ambient_authority, fs_utf8::Dir};

use super::*;
#[cfg(any(unix, windows))]
use crate::fixture::loader_entry_open::open_entry_file;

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

#[test]
fn a_multi_component_entry_name_is_refused() {
    let (_workspace, _root, parent) = workspace_root();
    let refusal = open_entry_directory(&parent, "nested/entry")
        .expect_err("a multi-component name must be refused before opening");
    assert!(
        matches!(
            refusal,
            EntryOpenError::Io(ref error) if error.kind() == std::io::ErrorKind::InvalidInput
        ),
        "the refusal must report an invalid single-component name, got {refusal:?}"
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
fn a_symlink_to_the_inspected_entry_is_refused() {
    use std::os::unix::fs::symlink;
    let (_workspace, root, parent) = workspace_root();
    let real_dir = root.join("sibling-dir");
    let dir_name = root.join("dir");
    fs::create_dir_all(&dir_name).expect("the directory must be creatable");
    fs::create_dir_all(&real_dir).expect("the sibling directory must be creatable");
    let file_name = root.join("file.rs");
    let sibling_file = root.join("sibling.rs");
    fs::write(&file_name, "fn main() {}\n").expect("the file must be writable");
    fs::write(&sibling_file, "fn main() {}\n").expect("the sibling file must be writable");

    fs::rename(&dir_name, &real_dir).expect("the directory must be movable to its sibling");
    symlink("sibling-dir", &dir_name).expect("the directory symlink must be creatable");
    let dir_refusal = open_entry_directory(&parent, "dir")
        .expect_err("a symlink to the inspected directory must be refused");
    assert!(
        matches!(dir_refusal, EntryOpenError::Symlink),
        "the refusal must report the directory symbolic link"
    );

    fs::rename(&file_name, &sibling_file).expect("the file must be movable to its sibling");
    symlink("sibling.rs", &file_name).expect("the file symlink must be creatable");
    let file_refusal = read_regular_file(&parent, "file.rs")
        .expect_err("a symlink to the inspected file must be refused");
    assert!(
        matches!(file_refusal, EntryOpenError::Symlink),
        "the refusal must report the file symbolic link"
    );
}

/// Which entry kind a transient-symlink test stages.
#[cfg(unix)]
#[derive(Clone, Copy)]
enum TransientEntry {
    Directory,
    RegularFile,
}

/// Build hooks that replace `name` with a symlink to `target` before the open
/// and move `target` back into `name` after a successful open.
#[cfg(unix)]
fn transient_symlink_hooks(
    root: &Utf8PathBuf,
    name: &str,
    target: &str,
) -> (impl FnOnce(), impl FnOnce()) {
    let link = root.join(name);
    let target_path = root.join(target);
    let before_link = link.clone();
    let before_target = target_path.clone();
    let before_target_name = target.to_owned();
    let before = move || {
        fs::rename(&before_link, &before_target)
            .expect("the real entry must move to its target name");
        std::os::unix::fs::symlink(&before_target_name, &before_link)
            .expect("the transient symlink must be creatable");
    };
    let after = move || {
        fs::remove_file(&link).expect("the transient symlink must be removable");
        fs::rename(&target_path, &link).expect("the target must move back into the checked name");
    };
    (before, after)
}

/// A symlink present at open time and replaced by its target immediately after
/// the open must be refused by the kernel open, not followed and confirmed.
#[cfg(unix)]
#[rstest::rstest]
#[case::directory(TransientEntry::Directory)]
#[case::regular_file(TransientEntry::RegularFile)]
fn a_transient_symlink_is_refused_at_the_kernel_open(#[case] entry: TransientEntry) {
    let (_workspace, root, parent) = workspace_root();
    let (name, target) = match entry {
        TransientEntry::Directory => ("entry", "target"),
        TransientEntry::RegularFile => ("file.rs", "target.rs"),
    };
    let real = root.join(name);
    match entry {
        TransientEntry::Directory => {
            fs::create_dir_all(&real).expect("the directory entry must be creatable");
        }
        TransientEntry::RegularFile => {
            fs::write(&real, "fn main() {}\n").expect("the file entry must be writable");
        }
    }
    let (before, after) = transient_symlink_hooks(&root, name, target);
    let refusal = match entry {
        TransientEntry::Directory => open_entry_directory_with(&parent, name, before, after)
            .expect_err("a transient symlink must be refused at the kernel open"),
        TransientEntry::RegularFile => read_regular_file_with(&parent, name, before, after)
            .expect_err("a transient symlink must be refused at the kernel open"),
    };
    assert!(
        matches!(refusal, EntryOpenError::Symlink),
        "the refusal must report the symbolic link, got {refusal:?}"
    );
}

#[cfg(any(unix, windows))]
#[test]
fn a_recreated_entry_after_open_is_refused() {
    const ORIGINAL: &str = "fn alpha() {}\n";
    const REPLACEMENT: &str = "fn bravo() {}\n";
    assert_eq!(
        ORIGINAL.len(),
        REPLACEMENT.len(),
        "the replacement file must have the same length as the original"
    );
    let (_workspace, root, parent) = workspace_root();
    let dir_name = root.join("dir");
    fs::create_dir_all(&dir_name).expect("the directory must be creatable");
    let opened_dir = open_entry_candidate(&parent, "dir").expect("the directory must open");
    fs::remove_dir_all(&dir_name).expect("the opened directory must be removable");
    fs::create_dir_all(&dir_name).expect("the replacement directory must be creatable");
    let dir_refusal = verify_entry_name(&parent, "dir", &opened_dir)
        .expect_err("a directory recreated after its open must be refused");
    assert!(
        matches!(dir_refusal, EntryOpenError::Changed),
        "the refusal must report the changed directory"
    );

    let file_name = root.join("file.rs");
    fs::write(&file_name, ORIGINAL).expect("the file must be writable");
    let opened_file = open_entry_file(&parent, "file.rs").expect("the file must open");
    let file_metadata = opened_file
        .metadata()
        .expect("the opened file must have metadata");
    fs::remove_file(&file_name).expect("the opened file must be removable");
    fs::write(&file_name, REPLACEMENT).expect("the replacement file must be writable");
    let file_refusal = require_same_file(&parent, "file.rs", &file_metadata)
        .expect_err("a file recreated after its open must be refused");
    assert!(
        matches!(file_refusal, EntryOpenError::Changed),
        "the refusal must report the changed file"
    );
}
