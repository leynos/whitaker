//! Platform tests for kernel no-follow entry opening.
//!
//! The Linux tests run a scenario under `strace` to confirm the kernel
//! `O_NOFOLLOW` open is used for both a directory and a regular file. The
//! Unix tests replace the retained parent's path before the open and confirm
//! the open still reads the retained directory's entry.

#![cfg(unix)]

use std::fs;

use camino::Utf8PathBuf;
use cap_std::{ambient_authority, fs_utf8::Dir};

use crate::fixture::loader_entry::{EntryOpenError, open_entry_directory, read_regular_file};

/// Build a temporary workspace root and an open capability for it.
fn workspace_root() -> (tempfile::TempDir, Utf8PathBuf, Dir) {
    let workspace = tempfile::tempdir().expect("a temporary directory must be creatable");
    let root = Utf8PathBuf::from_path_buf(workspace.path().to_path_buf())
        .expect("the test path must be UTF-8");
    let parent = Dir::open_ambient_dir(&root, ambient_authority()).expect("the root must open");
    (workspace, root, parent)
}

/// Assert the trace shows no-follow opens for the named directory and file.
///
/// The opens are relative to the retained parent's directory descriptor
/// (`openat` with a plain entry name), so the name in the trace is the bare
/// entry name rather than a path beneath a descriptor directory.
#[cfg(target_os = "linux")]
fn assert_named_no_follow_opens(log: &str) {
    for name in ["\"entry\"", "\"file.rs\""] {
        let matched = log.lines().any(|line| {
            line.contains("openat") && line.contains(name) && line.contains("O_NOFOLLOW")
        });
        assert!(
            matched,
            "the trace must show an O_NOFOLLOW open for `{name}`"
        );
    }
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
            "fixture::loader_entry_open::tests::manual_resolver_follow_scenario_is_refused",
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
        assert_named_no_follow_opens(&log);
    }
}

/// Scenario run under `strace` by [`the_linux_entry_open_uses_a_kernel_no_follow_open`],
/// which also passes when run directly.
#[cfg(unix)]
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

/// Which retained-parent entry a replacement test stages.
#[cfg(unix)]
#[derive(Clone, Copy)]
enum ParentEntry {
    Directory,
    RegularFile,
}

/// Replace the retained parent's path with a decoy before opening its child,
/// and confirm the open still reads the retained directory's entry.
#[cfg(unix)]
#[rstest::rstest]
#[case::directory(ParentEntry::Directory)]
#[case::regular_file(ParentEntry::RegularFile)]
fn a_replaced_parent_path_does_not_redirect_the_entry_open(#[case] entry: ParentEntry) {
    let (_workspace, root, _parent) = workspace_root();
    let moved = root.join("moved");
    let retained = root.join("parent");
    let decoy = root.join("decoy");
    fs::create_dir_all(&retained).expect("the retained directory must be creatable");
    fs::create_dir_all(&decoy).expect("the decoy directory must be creatable");
    match entry {
        ParentEntry::Directory => {
            fs::create_dir_all(retained.join("entry"))
                .expect("the retained entry must be creatable");
            fs::create_dir_all(decoy.join("entry")).expect("the decoy entry must be creatable");
            fs::write(retained.join("entry").join("marker.txt"), "retained\n")
                .expect("the retained marker must be writable");
            fs::write(decoy.join("entry").join("marker.txt"), "decoy\n")
                .expect("the decoy marker must be writable");
        }
        ParentEntry::RegularFile => {
            fs::write(retained.join("file.rs"), "fn retained() {}\n")
                .expect("the retained file must be writable");
            fs::write(decoy.join("file.rs"), "fn decoy() {}\n")
                .expect("the decoy file must be writable");
        }
    }
    let retained_parent = Dir::open_ambient_dir(&retained, ambient_authority())
        .expect("the retained parent must open");
    fs::rename(&retained, &moved).expect("the retained directory must be movable");
    fs::rename(&decoy, &retained).expect("the decoy must replace the retained path");
    let opened = match entry {
        ParentEntry::Directory => {
            open_entry_directory(&retained_parent, "entry").and_then(|opened| {
                opened
                    .read_to_string("marker.txt")
                    .map_err(EntryOpenError::Io)
            })
        }
        ParentEntry::RegularFile => read_regular_file(&retained_parent, "file.rs")
            .map(|bytes| String::from_utf8(bytes).expect("the retained file must be UTF-8")),
    }
    .expect("the retained parent's entry must still open");
    let expected = match entry {
        ParentEntry::Directory => "retained\n",
        ParentEntry::RegularFile => "fn retained() {}\n",
    };
    assert_eq!(
        opened, expected,
        "the open must read the retained parent's entry, not the decoy"
    );
}

/// The open refuses a symbolic link at the final component on Unix.
#[cfg(unix)]
#[test]
fn a_final_symlink_is_refused_by_the_kernel_open() {
    use std::os::unix::fs::symlink;
    let (_workspace, root, parent) = workspace_root();
    fs::create_dir_all(root.join("real")).expect("the real directory must be creatable");
    symlink("real", root.join("entry")).expect("the symlink must be creatable");
    let refusal = open_entry_directory(&parent, "entry")
        .expect_err("a final symlink must be refused by the kernel open");
    assert!(
        matches!(refusal, EntryOpenError::Symlink),
        "the refusal must report the symbolic link, got {refusal:?}"
    );
}
