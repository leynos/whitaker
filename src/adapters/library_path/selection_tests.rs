//! Tests that resolution names one directory for the installed suite.
//!
//! Dylint loads every library in every directory it is given, so a second copy
//! of the suite makes `--lib` fail and `--all` run the suite again.

use camino::{Utf8Path, Utf8PathBuf};
use rstest::rstest;
use tempfile::TempDir;
use whitaker_installer::{
    bootstrap::{BOOTSTRAP_SCHEMA, BootstrapLayout, BootstrapMetadata, StoredPath},
    dirs::BaseDirs,
};

use super::{
    LibraryPath,
    active_library_path,
    resolve_library_path,
    tests::{
        TempBaseDirs,
        candidate,
        create_library_directory,
        create_test_directory,
        utf8_path,
        write_record,
    },
};

/// Build the resolution that names `directories` and nothing else.
fn resolved(directories: &[&Utf8PathBuf]) -> LibraryPath {
    LibraryPath::Resolved {
        path: std::env::join_paths(directories.iter().map(|path| path.as_std_path()))
            .expect("temporary paths should form an environment path list"),
        candidates: directories.len(),
    }
}

/// Record an installation whose libraries are in `library_dir`.
fn write_bootstrap(dirs: &dyn BaseDirs, library_dir: &Utf8Path) {
    let layout = BootstrapLayout::from_dirs(dirs).expect("the layout should resolve");
    BootstrapMetadata {
        schema_version: BOOTSTRAP_SCHEMA,
        dylint_version: "6.3.0".to_owned(),
        snapshot_commit: "0123456789abcdef".to_owned(),
        toolchain: "nightly-2026-05-28".to_owned(),
        library_dir: StoredPath::new(library_dir, layout.data_root()),
        suite_version: None,
    }
    .write(&layout.metadata_path())
    .expect("bootstrap metadata should be written");
}

/// Record a staging directory for two nightlies and return both.
fn record_two_nightlies(temporary: &TempDir) -> (Utf8PathBuf, Utf8PathBuf) {
    let current = create_library_directory(temporary, "nightly-2026-05-28");
    let other = create_library_directory(temporary, "nightly-2026-11-26");
    let record = serde_json::json!({
        "nightly-2026-05-28": current.as_str(),
        "nightly-2026-11-26": other.as_str(),
    });
    write_record(&utf8_path(temporary.path()), record.to_string().as_bytes());
    (current, other)
}

/// Verify that only the current installation is used when two nightlies are
/// recorded.
#[test]
fn the_bootstrap_directory_is_used_alone_when_two_nightlies_are_recorded() {
    let temporary = TempDir::new().expect("temporary directories should be created");
    let dirs = TempBaseDirs::new(&temporary);
    let (current, _) = record_two_nightlies(&temporary);
    write_bootstrap(&dirs, &current);

    let actual = active_library_path(Some(&dirs), None).expect("the installation should resolve");

    assert_eq!(
        actual,
        resolved(&[&current]),
        "only the installation the bootstrap records should be used"
    );
}

/// Verify that the recorded installations are used when the current one has been
/// removed, or holds no libraries.
#[rstest]
#[case::removed(false)]
#[case::empty(true)]
fn an_unusable_bootstrap_directory_falls_back_to_the_recorded_directories(#[case] exists: bool) {
    let temporary = TempDir::new().expect("temporary directories should be created");
    let dirs = TempBaseDirs::new(&temporary);
    let recorded = create_library_directory(&temporary, "recorded");
    // The toolchain is one this host cannot have a default directory for, so
    // the result does not depend on what is installed here.
    let record = serde_json::json!({ "nightly-test": recorded.as_str() });
    write_record(&utf8_path(temporary.path()), record.to_string().as_bytes());
    let current = if exists {
        create_test_directory(&temporary, "current")
    } else {
        utf8_path(&temporary.path().join("current"))
    };
    write_bootstrap(&dirs, &current);

    let actual = active_library_path(Some(&dirs), None).expect("the record should resolve");

    let LibraryPath::Resolved { path, .. } = actual else {
        panic!("a recorded directory should be used, got: {actual:?}");
    };
    assert_eq!(
        std::env::split_paths(&path).next(),
        Some(recorded.into_std_path_buf()),
        "the recorded directory should come first"
    );
}

/// Verify that an explicit setting still wins over a recorded installation.
#[test]
fn an_explicit_path_wins_over_the_bootstrap_directory() {
    let temporary = TempDir::new().expect("temporary directories should be created");
    let dirs = TempBaseDirs::new(&temporary);
    write_bootstrap(&dirs, &create_library_directory(&temporary, "current"));
    let explicit = std::ffi::OsString::from("/custom/dylint/lib");

    let actual = active_library_path(Some(&dirs), Some(&explicit))
        .expect("an explicit path never reads the installation");

    assert_eq!(
        actual,
        LibraryPath::Explicit(explicit),
        "the explicit setting should win over the recorded installation"
    );
}

/// Keep the first directory that holds libraries for a toolchain.
///
/// The three directories are the recorded one, the source build and the
/// prebuilt one. `complete` names those that hold a suite, `empty` those an
/// interrupted install left with none, and `expected` the winner.
#[rstest]
#[case::recorded_first(&["recorded", "build", "prebuilt"], &[], "recorded")]
#[case::build_before_prebuilt(&["build", "prebuilt"], &[], "build")]
#[case::prebuilt_last(&["prebuilt"], &[], "prebuilt")]
#[case::empty_directories_skipped(&["prebuilt"], &["recorded", "build"], "prebuilt")]
fn one_directory_is_kept_for_each_toolchain(
    #[case] complete: &[&str],
    #[case] empty: &[&str],
    #[case] expected: &str,
) {
    let temporary = TempDir::new().expect("temporary directories should be created");
    for name in complete {
        create_library_directory(&temporary, name);
    }
    for name in empty {
        create_test_directory(&temporary, name);
    }
    let named = |name: &str| candidate("nightly", utf8_path(&temporary.path().join(name)));

    let actual = resolve_library_path(
        vec![named("recorded")],
        vec![named("build"), named("prebuilt")],
    )
    .expect("an existing directory should resolve");

    assert_eq!(
        actual,
        resolved(&[&utf8_path(&temporary.path().join(expected))]),
        "only the {expected} directory should be kept"
    );
}

/// Verify that each toolchain keeps its own directory when no installation is
/// current.
#[test]
fn different_toolchains_each_keep_a_directory() {
    let temporary = TempDir::new().expect("temporary directories should be created");
    let stable = create_library_directory(&temporary, "stable");
    let nightly = create_library_directory(&temporary, "nightly");
    let active = create_library_directory(&temporary, "active");

    let actual = resolve_library_path(
        vec![
            candidate("stable", stable.clone()),
            candidate("nightly", nightly.clone()),
        ],
        vec![candidate("active", active.clone())],
    )
    .expect("existing directories should join");

    assert_eq!(
        actual,
        resolved(&[&stable, &nightly, &active]),
        "each toolchain should keep its own directory, in precedence order"
    );
}
