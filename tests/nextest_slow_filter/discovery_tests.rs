//! Regression cases for Cargo-layout discovery.
//!
//! These cases drive the real discovery function over temporary fixture trees,
//! so the directory, dotfile, and non-Rust rules are exercised rather than
//! modelled. They are split from the classifier cases to keep each file within
//! the limit `AGENTS.md` sets.

use cap_std::fs_utf8::Dir;

use super::{
    classifier::convention_violations,
    discovery::{TestTarget, discover_test_targets},
    manifest::read_manifest,
    markers::REQUIRED_DEFAULT_FILTER,
    open_repository,
    support::single_violation,
};

/// The discovery regression: an undeclared `tests/*/main.rs` split is found.
///
/// This is the case a root-level `*.rs` scan misses, and it drives the real
/// [`discover_test_targets`] over a fixture tree rather than constructing a
/// list. If directory discovery stopped working, only `slow_extra.rs` would be
/// reported and the split would pass unremarked.
#[test]
fn an_undeclared_directory_target_main_rs_is_discovered_and_reported() {
    let (_directory, root) = fixture_root().expect("the fixture root must open");
    write_fixture(
        &root,
        "pkg/tests/slow_extra.rs",
        "//! Declared slow.\n//! nextest-slow\n",
    )
    .expect("the slow fixture source must be written");
    write_fixture(
        &root,
        "pkg/tests/extra_part/main.rs",
        "//! A split part that declares nothing.\n",
    )
    .expect("the split fixture source must be written");
    write_fixture(
        &root,
        "pkg/tests/support_module/mod.rs",
        "//! A support module.\n",
    )
    .expect("the support fixture source must be written");
    write_fixture(&root, "pkg/tests/.hidden.rs", "//! nextest-slow\n")
        .expect("the dotfile fixture must be written");
    write_fixture(&root, "pkg/tests/notes.txt", "not a test target\n")
        .expect("the non-Rust fixture must be written");

    let targets = discover_test_targets(&root, "pkg/tests")
        .expect("the fixture tests directory must be discoverable");
    let names: Vec<&str> = targets.iter().map(TestTarget::name).collect();
    assert_eq!(
        names,
        vec!["extra_part", "slow_extra"],
        concat!(
            "discovery must report the directory target by its directory name and ignore a module ",
            "directory with no main.rs",
        )
    );

    let violations = convention_violations(&targets, REQUIRED_DEFAULT_FILTER);
    let violation = single_violation(
        &violations,
        "the undeclared directory split must be reported",
    );
    assert!(
        violation.contains("extra_part") && violation.contains("pkg/tests/extra_part/main.rs"),
        "the failure must name the directory target and its path; got {violation:?}"
    );
}

/// Build a temporary capability root for a discovery fixture.
fn fixture_root() -> Result<(tempfile::TempDir, Dir), String> {
    let directory = tempfile::tempdir()
        .map_err(|error| format!("cannot create the fixture directory: {error}"))?;
    let path = camino::Utf8Path::from_path(directory.path())
        .ok_or_else(|| "the fixture path must be UTF-8".to_owned())?;
    let root = open_repository(path)?;
    Ok((directory, root))
}

/// Write one fixture source, creating its parent directories.
fn write_fixture(root: &Dir, path: &str, contents: &str) -> Result<(), String> {
    if let Some(parent) = camino::Utf8Path::new(path).parent() {
        root.create_dir_all(parent)
            .map_err(|error| format!("cannot create {parent}: {error}"))?;
    }
    root.write(path, contents)
        .map_err(|error| format!("cannot write {path}: {error}"))
}

/// A missing manifest is reported rather than treated as an empty one.
#[test]
fn a_missing_manifest_is_reported() {
    let (_directory, root) = fixture_root().expect("the fixture root must open");
    assert!(
        read_manifest(&root, "missing").is_err(),
        "a missing manifest must be reported, not treated as empty"
    );
}

/// A missing tests directory is reported rather than treated as empty.
#[test]
fn a_missing_tests_directory_is_reported() {
    let (_directory, root) = fixture_root().expect("the fixture root must open");
    assert!(
        discover_test_targets(&root, "missing/tests").is_err(),
        "a missing tests directory must be reported, not treated as empty"
    );
}

/// A `main.rs` that is a directory is a non-`NotFound` read failure.
#[test]
fn a_main_rs_directory_is_reported() {
    let (_directory, root) = fixture_root().expect("the fixture root must open");
    root.create_dir_all("pkg/tests/extra_part/main.rs")
        .expect("the directory-shaped main must be created");
    assert!(
        discover_test_targets(&root, "pkg/tests").is_err(),
        "a `main.rs` that cannot be read must be reported, not treated as absent"
    );
}

/// A metadata failure other than `NotFound` is propagated.
///
/// A self-referential symlink makes `metadata` fail with a loop rather than
/// `NotFound`, which is the branch a silent `is_ok()` check would swallow.
#[cfg(unix)]
#[test]
fn a_metadata_failure_other_than_not_found_is_reported() {
    let (_directory, root) = fixture_root().expect("the fixture root must open");
    root.create_dir_all("pkg/tests/extra_part")
        .expect("the split fixture directory must be created");
    root.symlink("main.rs", "pkg/tests/extra_part/main.rs")
        .expect("the self-referential symlink must be created");
    assert!(
        discover_test_targets(&root, "pkg/tests").is_err(),
        "a metadata failure other than NotFound must be reported"
    );
}

/// An unreadable direct source is reported and named.
///
/// A dangling symlink named `extra.rs` makes the source read fail; discovery
/// must propagate that failure rather than silently omitting the target.
#[cfg(unix)]
#[test]
fn an_unreadable_direct_source_is_reported() {
    let (_directory, root) = fixture_root().expect("the fixture root must open");
    root.create_dir_all("pkg/tests")
        .expect("the fixture tests directory must be created");
    root.symlink("missing.rs", "pkg/tests/extra.rs")
        .expect("the dangling symlink must be created");
    let error = discover_test_targets(&root, "pkg/tests")
        .expect_err("an unreadable direct source must be reported");
    assert!(
        error.contains("pkg/tests/extra.rs"),
        "the failure must name the unreadable file; got {error:?}"
    );
}
