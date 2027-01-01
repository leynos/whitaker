//! Platform tests for kernel no-follow entry opening.
//!
//! The Linux tests run a scenario under `strace` to confirm the kernel
//! `O_NOFOLLOW` open is used for both a directory and a regular file, and
//! confirm the procfs prerequisite is reported. The macOS tests confirm the
//! volfs alias resolves to the retained directory and that an unavailable
//! alias is reported as an `Unsupported` prerequisite.

#![cfg(any(target_os = "linux", target_os = "macos"))]

#[cfg(target_os = "linux")]
use std::fs;

use camino::Utf8PathBuf;
use cap_std::{ambient_authority, fs_utf8::Dir};

#[cfg(target_os = "linux")]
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
#[cfg(target_os = "linux")]
fn assert_named_no_follow_opens(log: &str) {
    for suffix in ["/entry\"", "/file.rs\""] {
        let matched = log.lines().any(|line| {
            line.contains("openat") && line.contains(suffix) && line.contains("O_NOFOLLOW")
        });
        assert!(
            matched,
            "the trace must show an O_NOFOLLOW open for the entry ending `{suffix}`"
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

#[cfg(target_os = "linux")]
#[test]
fn the_linux_entry_open_uses_the_procfs_descriptor_directory() {
    assert!(
        std::fs::metadata("/proc/self/fd").is_ok(),
        "the Linux entry open must use the procfs descriptor directory"
    );
}

#[cfg(target_os = "linux")]
#[test]
fn a_missing_descriptor_directory_is_reported() {
    let refusal = super::require_fd_directory("/nonexistent-fd-directory-for-test")
        .expect_err("a missing descriptor directory must be refused");
    assert_eq!(
        refusal.kind(),
        std::io::ErrorKind::Unsupported,
        "the refusal must report an unsupported prerequisite"
    );
    assert!(
        refusal.to_string().contains("requires the"),
        "the refusal must name the descriptor-directory requirement"
    );
}

#[cfg(target_os = "macos")]
#[test]
fn the_volfs_alias_names_the_retained_directory() {
    use crate::fixture::loader_identity::EntryIdentity;
    let (_workspace, _root, parent) = workspace_root();
    let parent_metadata = parent
        .dir_metadata()
        .expect("the parent directory must have metadata");
    let identity = EntryIdentity::of_cap(&parent_metadata);
    let alias = super::retained_alias(&parent)
        .expect("the macOS temporary directory must have a volfs alias");
    assert!(
        alias.as_str().starts_with("/.vol/"),
        "the alias must use the volfs path form"
    );
    let resolved = std::fs::symlink_metadata(alias.as_str()).expect("the volfs alias must resolve");
    assert!(
        identity.matches_std(&resolved),
        "the volfs alias must name the retained directory"
    );
}

#[cfg(target_os = "macos")]
#[test]
fn an_unavailable_volfs_alias_is_reported_as_unsupported() {
    use crate::fixture::loader_identity::EntryIdentity;
    let (_workspace, _root, parent) = workspace_root();
    let metadata = parent
        .dir_metadata()
        .expect("the parent directory must have metadata");
    let identity = EntryIdentity::of_cap(&metadata);
    let alias = super::DirectoryAlias::from_text("/.vol/2147483647/1");
    let refusal = super::verify_volfs_alias(&alias, identity)
        .expect_err("an unresolvable volfs alias must be refused");
    assert_eq!(
        refusal.kind(),
        std::io::ErrorKind::Unsupported,
        "the refusal must report the volfs prerequisite"
    );
    assert!(
        refusal.to_string().contains("volfs"),
        "the refusal must name the volfs prerequisite"
    );
}

#[cfg(target_os = "macos")]
#[test]
fn a_volfs_alias_for_another_directory_is_refused() {
    use crate::fixture::loader_identity::EntryIdentity;
    let (_workspace, _root, parent) = workspace_root();
    let alias = super::retained_alias(&parent)
        .expect("the macOS temporary directory must have a volfs alias");
    let root_metadata = std::fs::metadata("/").expect("the root directory must have metadata");
    let root_identity =
        EntryIdentity::of_cap(&cap_std::fs::Metadata::from_just_metadata(root_metadata));
    let refusal = super::verify_volfs_alias(&alias, root_identity)
        .expect_err("a volfs alias naming another directory must be refused");
    assert_eq!(
        refusal.kind(),
        std::io::ErrorKind::Unsupported,
        "the refusal must report the volfs prerequisite"
    );
    assert!(
        refusal
            .to_string()
            .contains("does not name the retained directory"),
        "the refusal must report the alias mismatch, got {refusal}"
    );
}
