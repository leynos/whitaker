//! Model the integration-test targets Cargo discovers from a package layout.
//!
//! Cargo's rules for the `tests` directory are narrower than a recursive scan
//! and wider than a `*.rs` listing. A direct `tests/*.rs` file is a target
//! named after the file; a `tests/<dir>/main.rs` is a target named after the
//! directory; a subdirectory with any other entry is only a support module;
//! and dotfiles are skipped. Explicit `[[test]]` entries are handled by
//! [`super::manifest`].
//!
//! Modelling the directory rule is what closes the split hole: an unprefixed
//! `tests/extra_part/main.rs` is a real binary the prefix filter never sees, so
//! discovery has to produce it before the classifier can reject it.

use cap_std::fs_utf8::Dir;

use super::markers::Classification;

/// One Cargo test target and what its source declares.
#[derive(Debug)]
pub(crate) struct TestTarget {
    /// The binary name nextest reports.
    name: String,
    /// The target's source path relative to the workspace root.
    pub(crate) relative_path: String,
    /// The declaration read from the source.
    pub(crate) classification: Classification,
}

impl TestTarget {
    /// Return the binary name nextest reports.
    pub(crate) fn name(&self) -> &str { &self.name }

    /// Build a target from a direct `tests/<file>.rs` source.
    pub(crate) fn relative(name: &str, classification: Classification) -> Self {
        Self {
            name: name.to_owned(),
            relative_path: format!("tests/{name}.rs"),
            classification,
        }
    }

    /// Build a target from a `tests/<dir>/main.rs` source.
    pub(crate) fn directory(name: &str, classification: Classification) -> Self {
        Self {
            name: name.to_owned(),
            relative_path: format!("tests/{name}/main.rs"),
            classification,
        }
    }
}

/// Return the test targets Cargo discovers under `<package_root>/tests`.
///
/// The marker is read from the source rather than inferred from the name,
/// which is what lets a renamed target still declare its intent and lets an
/// unmarked new target be caught.
pub(crate) fn cargo_test_targets(
    root: &Dir,
    package_root: &str,
) -> Result<Vec<TestTarget>, String> {
    let tests_directory = format!("{package_root}/tests");
    discover_test_targets(root, &tests_directory)
}

/// Discover the test targets under a `tests` directory inside `root`.
///
/// Split from [`cargo_test_targets`] so discovery itself, rather than a
/// hand-built target list, can be exercised against a fixture tree. A direct
/// construction would still pass if directory discovery stopped working, which
/// is the case the regression test exists to catch.
pub(crate) fn discover_test_targets(
    root: &Dir,
    tests_directory: &str,
) -> Result<Vec<TestTarget>, String> {
    let entries = root
        .read_dir(tests_directory)
        .map_err(|error| format!("cannot read {tests_directory}: {error}"))?;

    let mut targets = Vec::new();
    for entry_result in entries {
        let entry = entry_result
            .map_err(|error| format!("cannot read an entry under {tests_directory}: {error}"))?;
        let file_name = entry.file_name().map_err(|error| {
            format!("cannot read an entry name under {tests_directory}: {error}")
        })?;
        if file_name.starts_with('.') {
            continue;
        }
        let is_directory = entry
            .file_type()
            .map_err(|error| format!("cannot inspect {tests_directory}/{file_name}: {error}"))?
            .is_dir();
        if is_directory {
            let main_source = format!("{tests_directory}/{file_name}/main.rs");
            match root.metadata(&main_source) {
                Ok(_) => {
                    let contents = root
                        .read_to_string(&main_source)
                        .map_err(|error| format!("cannot read {main_source}: {error}"))?;
                    targets.push(TestTarget {
                        name: file_name,
                        relative_path: main_source,
                        classification: Classification::of(&contents),
                    });
                }
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => {
                    return Err(format!(
                        "cannot inspect {main_source}: {error}; a directory whose `main.rs` \
                         cannot be inspected may be a target this scan would miss"
                    ));
                }
            }
            continue;
        }
        let Some(stem) = file_name.strip_suffix(".rs") else {
            continue;
        };
        let source = format!("{tests_directory}/{file_name}");
        let contents = root
            .read_to_string(&source)
            .map_err(|error| format!("cannot read {source}: {error}"))?;
        targets.push(TestTarget {
            name: stem.to_owned(),
            relative_path: source,
            classification: Classification::of(&contents),
        });
    }

    targets.sort_by(|left, right| left.name.cmp(&right.name));
    Ok(targets)
}
