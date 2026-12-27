//! Tests for library-path resolution and installation-record handling.

use std::{
    ffi::{OsStr, OsString},
    path::PathBuf,
};

use camino::{Utf8Path, Utf8PathBuf};
use cap_std::{ambient_authority, fs_utf8::Dir};
use tempfile::TempDir;
use whitaker_installer::{
    crate_name::CrateName,
    dependency_binaries::host_target,
    dirs::BaseDirs,
    installation_record::InstallationRecordError,
    resolution::SUITE_CRATE,
    stager::Stager,
};

use super::{
    Candidate,
    LibraryPath,
    LibraryPathKind,
    active_library_path,
    prebuilt_library_path,
    recorded_candidates,
    resolve_library_path,
};
use crate::ports::CliError;

/// Convert a temporary path to the UTF-8 form the installer uses.
pub(super) fn utf8_path(path: &std::path::Path) -> Utf8PathBuf {
    Utf8PathBuf::from_path_buf(path.to_path_buf())
        .expect("temporary test paths should be valid UTF-8")
}

/// Name `directory` as the libraries built for `toolchain`.
pub(super) fn candidate(toolchain: &str, directory: Utf8PathBuf) -> Candidate {
    Candidate {
        toolchain: toolchain.to_owned(),
        directory,
    }
}

/// Open `path`, a temporary directory the test owns, as a filesystem capability.
fn open_root(path: &Utf8Path) -> Dir {
    Dir::open_ambient_dir(path, ambient_authority())
        .expect("temporary directory should be opened as a filesystem capability")
}

/// Create `name` inside `temporary`, holding a staged suite, and return its path.
pub(super) fn create_library_directory(temporary: &TempDir, name: &str) -> Utf8PathBuf {
    create_directory_with(temporary, name, SUITE_CRATE)
}

/// Create `name` inside `temporary`, holding one lint without the suite.
pub(super) fn create_lint_directory(temporary: &TempDir, name: &str) -> Utf8PathBuf {
    create_directory_with(temporary, name, "module_max_lines")
}

/// Create `name` inside `temporary`, holding the staged library of `krate`.
fn create_directory_with(temporary: &TempDir, name: &str, krate: &str) -> Utf8PathBuf {
    let directory = create_test_directory(temporary, name);
    open_root(&directory)
        .write(staged_filename(krate), b"")
        .expect("the staged library should be written");
    directory
}

/// Name the staged library of `krate`.
pub(super) fn staged_filename(krate: &str) -> String {
    Stager::new(Utf8PathBuf::from("unused"), "nightly-test")
        .staged_filename(&CrateName::from(krate))
}

/// Create `name` inside `temporary` and return its UTF-8 path.
pub(super) fn create_test_directory(temporary: &TempDir, name: &str) -> Utf8PathBuf {
    let root = open_root(
        Utf8Path::from_path(temporary.path()).expect("temporary path should be valid UTF-8"),
    );
    root.create_dir_all(name)
        .expect("test directory should be created inside the temporary directory");

    utf8_path(&temporary.path().join(name))
}

/// A [`BaseDirs`] implementation rooted at a temporary directory.
///
/// The record tests need a data directory they own. Redirecting the
/// platform directory through an environment variable works on Unix only,
/// so the directory is injected instead and the tests behave the same on
/// every platform.
pub(super) struct TempBaseDirs {
    root: PathBuf,
}

impl TempBaseDirs {
    /// Anchor the platform directories inside `temporary`'s tree.
    pub(super) fn new(temporary: &TempDir) -> Self {
        Self {
            root: temporary.path().to_path_buf(),
        }
    }
}

impl BaseDirs for TempBaseDirs {
    fn home(&self) -> Option<PathBuf> { None }

    fn executables(&self) -> Option<PathBuf> { None }

    fn whitaker_data(&self) -> Option<PathBuf> { Some(self.root.join("whitaker")) }
}

/// A [`BaseDirs`] with no platform directories at all.
struct AbsentBaseDirs;

impl BaseDirs for AbsentBaseDirs {
    fn home(&self) -> Option<PathBuf> { None }

    fn executables(&self) -> Option<PathBuf> { None }

    fn whitaker_data(&self) -> Option<PathBuf> { None }
}

/// Write `contents` as the installation record under `data_home`.
pub(super) fn write_record(data_home: &Utf8Path, contents: &[u8]) -> Utf8PathBuf {
    let root = open_root(data_home);
    root.create_dir_all("whitaker")
        .expect("record directory should be created inside the temporary directory");
    root.write("whitaker/installed_lint_paths.json", contents)
        .expect("record should be written");
    data_home.join("whitaker/installed_lint_paths.json")
}

#[test]
fn an_injected_explicit_path_precedes_recorded_and_default_paths() {
    let expected = OsString::from("/custom/dylint/lib");

    let actual = active_library_path(None, Some(&expected))
        .expect("an explicit path never reads the record");

    assert_eq!(
        actual,
        LibraryPath::Explicit(expected.clone()),
        "the value the caller supplied must be the path Dylint is given"
    );
    assert_eq!(
        actual.kind(),
        LibraryPathKind::Explicit,
        "a caller-supplied value is the explicit kind, not a resolved list"
    );
}

#[test]
fn an_empty_explicit_setting_is_not_authoritative() {
    let actual = active_library_path(None, Some(OsStr::new("")))
        .expect("an empty setting leaves the record to be read");

    assert_ne!(
        actual.kind(),
        LibraryPathKind::Explicit,
        "a shell's `VAR=` must not suppress every resolved directory"
    );
}

#[test]
fn malformed_installation_record_is_reported() {
    let temporary = TempDir::new().expect("temporary directories should be created");
    let data_home = utf8_path(temporary.path());
    write_record(&data_home, b"not JSON");
    let dirs = TempBaseDirs::new(&temporary);

    let error =
        recorded_candidates(Some(&dirs)).expect_err("a malformed record must not be ignored");
    assert!(
        matches!(
            error,
            CliError::InstallationRecord {
                source: InstallationRecordError::Parse { .. }
            }
        ),
        "unexpected error: {error}"
    );
}

#[test]
fn unreadable_installation_record_is_reported() {
    let temporary = TempDir::new().expect("temporary directories should be created");
    let data_home = utf8_path(temporary.path());
    // A directory in place of the record opens but cannot be read, which
    // fails the same way an unreadable file does without depending on the
    // test runner's privileges.
    open_root(&data_home)
        .create_dir_all("whitaker/installed_lint_paths.json")
        .expect("a directory should stand in for the unreadable record");
    let dirs = TempBaseDirs::new(&temporary);

    let error =
        recorded_candidates(Some(&dirs)).expect_err("an unreadable record must not be ignored");
    assert!(
        matches!(
            error,
            CliError::InstallationRecord {
                source: InstallationRecordError::Io { .. }
            }
        ),
        "unexpected error: {error}"
    );
}

#[test]
fn absent_directory_provider_yields_no_recorded_paths() {
    let recorded = recorded_candidates(None).expect("no provider is not a failure");

    assert_eq!(recorded, Vec::<Candidate>::new());
}

#[test]
fn absent_installation_record_yields_no_recorded_paths() {
    let temporary = TempDir::new().expect("temporary directories should be created");
    let dirs = TempBaseDirs::new(&temporary);

    let recorded = recorded_candidates(Some(&dirs)).expect("a missing record is not a failure");
    assert_eq!(recorded, Vec::<Candidate>::new());
}

#[test]
fn a_recorded_path_that_cannot_be_inspected_is_reported_not_dropped() {
    let temporary = TempDir::new().expect("temporary directories should be created");
    let data_home = utf8_path(temporary.path());
    // An interior NUL makes the path unrepresentable to the operating system,
    // so inspecting it fails with something other than `NotFound` on every
    // platform. That stands in for the permission and I/O failures a real data
    // directory can produce without depending on the runner's privileges.
    let uninspectable = utf8_path(&std::env::temp_dir().join("whitaker\0uninspectable"));
    let record = serde_json::json!({ "nightly": uninspectable.as_str() });
    write_record(&data_home, record.to_string().as_bytes());
    let dirs = TempBaseDirs::new(&temporary);

    let recorded = recorded_candidates(Some(&dirs)).expect("the record itself should load");
    assert_eq!(recorded, vec![candidate("nightly", uninspectable)]);

    let error = resolve_library_path(None, recorded, Vec::new())
        .expect_err("a path that exists but cannot be inspected must be reported");
    assert!(
        matches!(error, CliError::LibraryPathUnusable { .. }),
        "unexpected error: {error}"
    );
}

#[test]
fn no_existing_directory_is_a_normal_no_candidate_result() {
    let temporary = TempDir::new().expect("temporary directories should be created");
    let missing = utf8_path(&temporary.path().join("missing"));

    let actual = resolve_library_path(
        None,
        vec![candidate("nightly", missing.clone())],
        vec![candidate("nightly", missing)],
    )
    .expect("a missing directory is not a failure");

    assert_eq!(actual, LibraryPath::NoCandidate);
    assert_eq!(actual.kind(), LibraryPathKind::NoCandidate);
    assert_eq!(actual.as_deref(), None);
}

#[cfg(unix)]
#[test]
fn an_unrepresentable_recorded_directory_does_not_hide_valid_paths() {
    let temporary = TempDir::new().expect("temporary directories should be created");
    let valid = create_library_directory(&temporary, "valid");
    let invalid = create_test_directory(&temporary, "invalid:directory");
    let expected = valid.clone().into_os_string();

    let actual = resolve_library_path(
        None,
        vec![candidate("nightly", invalid), candidate("stable", valid)],
        Vec::new(),
    )
    .expect("the surviving directory should join");

    assert_eq!(
        actual,
        LibraryPath::Resolved {
            path: expected,
            candidates: 1,
        }
    );
}

#[cfg(unix)]
#[test]
fn an_unusable_candidate_with_no_survivors_is_reported() {
    let temporary = TempDir::new().expect("temporary directories should be created");
    let invalid = create_test_directory(&temporary, "invalid:directory");

    let error = resolve_library_path(None, vec![candidate("nightly", invalid)], Vec::new())
        .expect_err("an unusable candidate must not look like nothing installed");

    assert!(
        matches!(error, CliError::LibraryPathUnusable { .. }),
        "unexpected error: {error}"
    );
}

#[test]
fn a_candidate_that_is_no_longer_a_directory_is_stale_not_broken() {
    let temporary = TempDir::new().expect("temporary directories should be created");
    let file = utf8_path(&temporary.path().join("recorded-file"));
    open_root(&utf8_path(temporary.path()))
        .write("recorded-file", b"not a directory")
        .expect("the file should be written");

    let actual = resolve_library_path(None, vec![candidate("nightly", file)], Vec::new())
        .expect("a path that is no longer a directory is a stale record");

    assert_eq!(actual, LibraryPath::NoCandidate);
}

#[test]
fn prebuilt_library_path_reports_an_unavailable_data_directory() {
    if host_target().is_none() {
        // A host with no recognized target triple has no prebuilt candidate,
        // so there is no directory call to fail.
        return;
    }

    let error = prebuilt_library_path(Some(&AbsentBaseDirs), "nightly-test")
        .expect_err("an absent data directory must be reported");

    assert!(
        matches!(error, CliError::PrebuiltLibraryPath { .. }),
        "unexpected error: {error}"
    );
}

#[test]
fn prebuilt_library_path_is_absent_without_a_directory_provider() {
    let resolved =
        prebuilt_library_path(None, "nightly-test").expect("no provider is not a failure");

    assert_eq!(resolved, None);
}
// weave: run 'weave explain src/adapters/library_path/tests.rs' for per-hunk detail, 'weave check'
// to verify your resolution
