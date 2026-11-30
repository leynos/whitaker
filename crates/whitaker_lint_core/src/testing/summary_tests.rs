//! Unit tests for the environment-gated summary writer.
//!
//! Tests do not mutate the process environment. The file-append behaviour is
//! tested through its path-taking helper, and the environment wrapper is
//! exercised in a child process whose variable is set at spawn time.

use std::{ffi::OsString, path::Path};

use camino::{Utf8Path, Utf8PathBuf};
use rstest::{fixture, rstest};
use tempfile::TempDir;
use whitaker_common::test_support::{ChildRole, child_test_path, run_in_child};

use super::{append_summary_if_requested, append_summary_to, summary_path, utf8_path};

/// The variable name these tests set, unique to this module.
const SUMMARY_ENV: &str = "WHITAKER_LINT_CORE_SUMMARY_TEST";

/// A freshly created directory for one test case.
#[fixture]
fn scratch() -> TempDir {
    // A fresh directory per case keeps summary files independent.
    tempfile::tempdir().expect("a scratch directory should be created")
}

/// Reads the summary file back as UTF-8.
fn read_summary(path: &Path) -> String {
    std::fs::read_to_string(path).expect("the summary file should be readable as UTF-8")
}

/// Returns a scratch path as the UTF-8 path the writer takes.
fn as_utf8(path: &Path) -> Utf8PathBuf {
    Utf8PathBuf::from_path_buf(path.to_path_buf()).expect("the scratch path should be UTF-8")
}

#[rstest]
fn appends_one_line_per_call(scratch: TempDir) {
    let path = scratch.path().join("summary.txt");
    let utf8 = as_utf8(&path);

    append_summary_to(&utf8, "first").expect("first append should succeed");
    append_summary_to(&utf8, "second").expect("second append should succeed");

    assert_eq!(read_summary(&path), "first\nsecond\n");
}

#[rstest]
fn creates_a_missing_file(scratch: TempDir) {
    let path = scratch.path().join("nested.txt");
    assert!(!path.exists());

    append_summary_to(&as_utf8(&path), "created").expect("append should create the file");

    assert_eq!(read_summary(&path), "created\n");
}

#[rstest]
fn rejects_a_path_without_a_parent_directory() {
    let error = append_summary_to(Utf8Path::new("bare-file-name.txt"), "x")
        .expect_err("a bare file name has no parent");

    assert_eq!(error.kind(), std::io::ErrorKind::InvalidInput);
}

#[rstest]
fn rejects_a_path_directly_inside_a_root() {
    let error = append_summary_to(Utf8Path::new("/summary-at-root.txt"), "x")
        .expect_err("a file directly inside a root would grant too much");

    assert_eq!(error.kind(), std::io::ErrorKind::InvalidInput);
}

#[rstest]
fn rejects_a_non_utf8_path() {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;

        let value = OsString::from(std::ffi::OsStr::from_bytes(b"/tmp/\xff\xfe.txt"));
        let error = utf8_path(SUMMARY_ENV, value).expect_err("a non-UTF-8 path cannot be opened");

        assert_eq!(error.kind(), std::io::ErrorKind::InvalidInput);
    }
}

#[test]
fn writes_to_the_path_named_by_the_variable() {
    let scratch = tempfile::tempdir().expect("a scratch directory should be created");
    let path = scratch.path().join("summary.txt");
    let value = path.to_str().expect("the scratch path should be UTF-8");
    let test_path = child_test_path(module_path!(), "writes_to_the_path_named_by_the_variable");

    let role = run_in_child(&test_path, &[(SUMMARY_ENV, Some(value))], || {
        append_summary_if_requested(SUMMARY_ENV, "child")
            .expect("the append under the child's variable should succeed");
    })
    .expect("the summary child test should pass");

    if role == ChildRole::Child {
        return;
    }
    assert_eq!(read_summary(&path), "child\n");
}

#[test]
fn an_unset_variable_is_not_an_error() {
    let test_path = child_test_path(module_path!(), "an_unset_variable_is_not_an_error");

    let role = run_in_child(&test_path, &[(SUMMARY_ENV, None)], || {
        assert!(
            summary_path(SUMMARY_ENV)
                .expect("reading an unset variable should succeed")
                .is_none()
        );
        append_summary_if_requested(SUMMARY_ENV, "ignored")
            .expect("an unset variable should not fail the writer");
    })
    .expect("the summary child test should pass");

    let _ = role;
}

#[test]
fn rejects_a_bare_name_from_the_variable() {
    let test_path = child_test_path(module_path!(), "rejects_a_bare_name_from_the_variable");

    let role = run_in_child(
        &test_path,
        &[(SUMMARY_ENV, Some("bare-file-name.txt"))],
        || {
            let error = append_summary_if_requested(SUMMARY_ENV, "x")
                .expect_err("a bare file name has no parent");
            assert_eq!(error.kind(), std::io::ErrorKind::InvalidInput);
        },
    )
    .expect("the summary child test should pass");

    let _ = role;
}
