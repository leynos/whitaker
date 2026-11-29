//! Unit tests for the environment-gated summary writer.

use std::{ffi::OsStr, path::Path};

use rstest::{fixture, rstest};
use tempfile::TempDir;
use whitaker_common::test_support::with_env_var;

use super::append_summary_if_requested;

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

#[rstest]
fn unset_variable_writes_nothing(scratch: TempDir) {
    let path = scratch.path().join("summary.txt");
    let target = path.clone();

    let result = temp_env::with_var_unset(SUMMARY_ENV, || {
        append_summary_if_requested(SUMMARY_ENV, "x")
    });

    assert!(result.is_ok(), "unset variable should succeed: {result:?}");
    assert!(!target.exists(), "unset variable should write nothing");
}

#[rstest]
fn set_variable_appends_one_line_per_call(scratch: TempDir) {
    let path = scratch.path().join("summary.txt");

    with_env_var(SUMMARY_ENV, path.as_os_str(), || {
        append_summary_if_requested(SUMMARY_ENV, "first").expect("first append should succeed");
        append_summary_if_requested(SUMMARY_ENV, "second").expect("second append should succeed");
    });

    assert_eq!(read_summary(&path), "first\nsecond\n");
}

#[rstest]
fn missing_file_is_created(scratch: TempDir) {
    let path = scratch.path().join("nested.txt");
    assert!(!path.exists());

    with_env_var(SUMMARY_ENV, path.as_os_str(), || {
        append_summary_if_requested(SUMMARY_ENV, "created").expect("append should create the file");
    });

    assert_eq!(read_summary(&path), "created\n");
}

#[rstest]
fn a_path_without_a_parent_directory_is_rejected() {
    let result = with_env_var(SUMMARY_ENV, OsStr::new("bare-file-name.txt"), || {
        append_summary_if_requested(SUMMARY_ENV, "x")
    });

    assert_eq!(
        result.expect_err("a bare file name has no parent").kind(),
        std::io::ErrorKind::InvalidInput
    );
}

#[rstest]
fn a_non_utf8_path_is_rejected() {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;

        let non_utf8 = OsStr::from_bytes(b"/tmp/\xff\xfe.txt");
        let result = with_env_var(SUMMARY_ENV, non_utf8, || {
            append_summary_if_requested(SUMMARY_ENV, "x")
        });

        assert_eq!(
            result
                .expect_err("a non-UTF-8 path cannot be opened")
                .kind(),
            std::io::ErrorKind::InvalidInput
        );
    }
}

#[rstest]
fn a_path_directly_inside_a_root_is_rejected() {
    let path = Path::new("/").join("summary-at-root.txt");

    let result = with_env_var(SUMMARY_ENV, path.as_os_str(), || {
        append_summary_if_requested(SUMMARY_ENV, "x")
    });

    assert_eq!(
        result
            .expect_err("a file directly inside a root would grant too much")
            .kind(),
        std::io::ErrorKind::InvalidInput
    );
}
