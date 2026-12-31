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
fn a_followed_symlink_with_the_target_moved_into_the_name_is_refused() {
    assert_followed_symlink_with_moved_target_is_refused();
}

/// Simulate a fallback resolver following a transient symlink and the target
/// being moved into the checked name before the identity check.
#[cfg(unix)]
fn assert_followed_symlink_with_moved_target_is_refused() {
    use std::os::unix::fs::symlink;
    let (_workspace, root, parent) = workspace_root();
    let inside = root.join("inside");
    let target_dir = root.join("target-dir");
    fs::create_dir_all(&inside).expect("the inspected directory must be creatable");
    fs::create_dir_all(&target_dir).expect("the target directory must be creatable");
    let inspected_dir = parent
        .symlink_metadata("inside")
        .expect("the inspected directory must have metadata");
    // Simulate the manual resolver: inspection sees `inside`, the name is
    // swapped for a symlink to `target-dir`, the open follows the symlink,
    // and the target is then moved into the checked name before the identity
    // check.
    fs::remove_dir_all(&inside).expect("the inspected directory must be removable");
    symlink("target-dir", &inside).expect("the directory symlink must be creatable");
    let opened_dir = parent
        .open_dir("inside")
        .expect("open_dir follows the directory symlink");
    fs::remove_file(&inside).expect("the symlink must be removable");
    fs::rename(&target_dir, &inside).expect("the target directory must be movable");
    let opened_dir_metadata = opened_dir
        .dir_metadata()
        .expect("the followed directory must have metadata");
    // The post-open name check alone would accept this sequence; the pre-open
    // inspection identity is what refuses it.
    require_same_entry(&parent, "inside", &opened_dir_metadata)
        .expect("the name check alone would accept the moved target");
    let dir_refusal =
        require_same_as_inspected(&opened_dir_metadata, &inspected_dir, EntryKind::Directory)
            .expect_err("a followed symlink with the target moved into the name must be refused");
    assert!(
        matches!(dir_refusal, EntryOpenError::Changed),
        "the refusal must report the changed directory"
    );

    let target_file = root.join("target.rs");
    fs::write(root.join("real.rs"), "fn main() {}\n").expect("the inspected file must be writable");
    fs::write(&target_file, "fn other() {}\n").expect("the target file must be writable");
    let inspected_file = parent
        .symlink_metadata("real.rs")
        .expect("the inspected file must have metadata");
    fs::remove_file(root.join("real.rs")).expect("the inspected file must be removable");
    symlink("target.rs", root.join("real.rs")).expect("the file symlink must be creatable");
    let followed_file = parent
        .open("real.rs")
        .expect("open follows the file symlink");
    fs::remove_file(root.join("real.rs")).expect("the symlink must be removable");
    fs::rename(&target_file, root.join("real.rs")).expect("the target file must be movable");
    let opened_file_metadata = followed_file
        .metadata()
        .expect("the followed file must have metadata");
    require_same_file(&parent, "real.rs", &opened_file_metadata)
        .expect("the name check alone would accept the moved target");
    let file_refusal = require_same_as_inspected(
        &opened_file_metadata,
        &inspected_file,
        EntryKind::RegularFile,
    )
    .expect_err("a followed file symlink with the target moved into the name must be refused");
    assert!(
        matches!(file_refusal, EntryOpenError::Changed),
        "the refusal must report the changed file"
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

/// Run the loader functions on a symlink to the inspected entry while
/// `openat2` is disabled, and confirm the kernel no-follow open is used.
#[cfg(target_os = "linux")]
#[test]
fn the_linux_entry_open_uses_a_kernel_no_follow_open() {
    let strace_available = std::process::Command::new("strace")
        .arg("-V")
        .output()
        .is_ok_and(|output| output.status.success());
    let workspace = tempfile::tempdir().expect("a trace directory must be creatable");
    let trace = workspace.path().join("trace.log");
    let exe = std::env::current_exe().expect("the test executable path must resolve");
    let mut command = std::process::Command::new(if strace_available { "strace" } else { "env" });
    if strace_available {
        command.args([
            "-f",
            "-e",
            "trace=openat,openat2",
            "-e",
            "inject=openat2:error=ENOSYS",
            "-o",
        ]);
        command.arg(&trace);
    }
    let output = command
        .arg(&exe)
        .args([
            "--exact",
            "fixture::loader_entry::tests::manual_resolver_follow_scenario_is_refused",
        ])
        .output()
        .expect("the child test executable must run");
    assert!(
        output.status.success(),
        "the child test must pass, stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("1 passed"),
        "the child must run and pass the follow-fallback scenario, stdout: {stdout}"
    );
    if strace_available {
        let log = fs::read_to_string(&trace).expect("the trace log must be readable");
        assert!(
            log.contains("O_NOFOLLOW"),
            "the trace must show the kernel no-follow open for the loader entries"
        );
    }
}

/// Scenario run under `strace` by [`the_linux_entry_open_uses_a_kernel_no_follow_open`],
/// which also passes when run directly.
#[cfg(target_os = "linux")]
#[test]
fn manual_resolver_follow_scenario_is_refused() {
    use std::os::unix::fs::symlink;
    let (_workspace, root, parent) = workspace_root();
    let sibling = root.join("sibling");
    let name = root.join("entry");
    fs::create_dir_all(&name).expect("the directory must be creatable");
    fs::create_dir_all(&sibling).expect("the sibling directory must be creatable");
    fs::rename(&name, &sibling).expect("the directory must be movable");
    symlink("sibling", &name).expect("the symlink must be creatable");
    let dir_refusal = open_entry_directory(&parent, "entry")
        .expect_err("the loader must refuse a symlink to the inspected directory");
    assert!(
        matches!(dir_refusal, EntryOpenError::Symlink),
        "the refusal must report the directory symbolic link"
    );
    let file = root.join("file.rs");
    let sibling_file = root.join("sibling.rs");
    fs::write(&file, "fn main() {}\n").expect("the file must be writable");
    fs::write(&sibling_file, "fn main() {}\n").expect("the sibling file must be writable");
    fs::rename(&file, &sibling_file).expect("the file must be movable");
    symlink("sibling.rs", &file).expect("the file symlink must be creatable");
    let file_refusal = read_regular_file(&parent, "file.rs")
        .expect_err("the loader must refuse a symlink to the file");
    assert!(
        matches!(file_refusal, EntryOpenError::Symlink),
        "the refusal must report the file symbolic link"
    );
}
