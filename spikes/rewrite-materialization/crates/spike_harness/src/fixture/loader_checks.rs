//! Fixture identity and declared-file checks for [`super::loader`].
//!
//! Split from the loader so both files stay within the repository's file-size
//! budget. These checks run before a fixture is compiled: the identifier must
//! be one safe path component matching its directory, and the `before/` tree
//! must hold exactly the manifest's declared files.

use spike_contract::{WorkspaceRelativePath, model::SourceMap};

use crate::{fixture::manifest::Manifest, spike_error::HarnessError};

/// Check that `manifest` agrees with its fixture directory and declared files.
///
/// Refuses identifiers that are not one safe path component matching the
/// fixture's directory name, declared files absent from `before/`, and
/// `before/` files the manifest does not declare.
///
/// # Errors
///
/// Returns [`HarnessError::Inconsistent`] naming the offending identifier or
/// path.
pub(super) fn check_fixture(
    requested: &str,
    manifest: &Manifest,
    before: &SourceMap,
) -> Result<(), HarnessError> {
    let identifier = &manifest.fixture;
    if identifier != requested || !is_safe_identifier(identifier) {
        let detail = format!(
            "fixture identifier `{identifier}` must be a safe component matching `{requested}`"
        );
        return Err(HarnessError::Inconsistent {
            fixture: identifier.clone(),
            detail,
        });
    }
    check_declared_files(requested, manifest, before)?;
    check_no_undeclared_files(requested, manifest, before)
}

/// Report whether `identifier` is a single safe path component.
fn is_safe_identifier(identifier: &str) -> bool {
    !identifier.is_empty()
        && !identifier.starts_with('.')
        && !identifier.contains(['/', '\\', ':', '\0'])
        && !identifier.chars().any(char::is_whitespace)
}

/// Check that every declared file exists in the `before/` tree.
fn check_declared_files(
    fixture: &str,
    manifest: &Manifest,
    before: &SourceMap,
) -> Result<(), HarnessError> {
    for declared in manifest.files.keys() {
        let path =
            WorkspaceRelativePath::new(declared).map_err(|fault| HarnessError::Inconsistent {
                fixture: String::from(fixture),
                detail: format!("`{declared}` is not workspace-relative: {fault}"),
            })?;
        if !before.contains_key(&path) {
            return Err(HarnessError::Inconsistent {
                fixture: String::from(fixture),
                detail: format!("`{declared}` is declared but the `before/` tree does not hold it"),
            });
        }
    }
    Ok(())
}

/// Refuse any `before/` file the manifest does not declare.
///
/// The snapshot check hashes only declared files while the compiler copies
/// the whole source map, so an undeclared `build.rs` would run unverified.
fn check_no_undeclared_files(
    fixture: &str,
    manifest: &Manifest,
    before: &SourceMap,
) -> Result<(), HarnessError> {
    let declared: std::collections::BTreeSet<_> = manifest
        .files
        .keys()
        .filter_map(|raw| WorkspaceRelativePath::new(raw).ok())
        .collect();
    before
        .keys()
        .find(|path| !declared.contains(*path))
        .map_or(Ok(()), |undeclared| {
            Err(HarnessError::Inconsistent {
                fixture: String::from(fixture),
                detail: format!("`{undeclared}` is present in `before/` but not declared"),
            })
        })
}

/// Refuse any fixture whose `Cargo.toml` declares dependencies.
///
/// The Exec plan requires fixture packages to have no dependencies. Offline
/// Cargo does not stop a local path dependency or a build script from running,
/// so both the `before/` tree and the `after/` tree (when a success fixture has
/// one) must declare an empty dependency set in every dependency table,
/// including target-specific `[target.*.dependencies]` tables.
pub(super) fn check_dependency_free(
    loaded: &super::loader::LoadedFixtureTree,
) -> Result<(), HarnessError> {
    for (side, sources) in [
        ("before", Some(&loaded.before)),
        ("after", loaded.after.as_ref()),
    ] {
        let Some(map) = sources else { continue };
        let Some(manifest_text) = map
            .iter()
            .find(|(path, _)| path.as_str() == "Cargo.toml")
            .map(|(_, text)| text)
        else {
            continue;
        };
        if let Some(table) = dependency_table(manifest_text) {
            return Err(HarnessError::Inconsistent {
                fixture: loaded.fixture.manifest.fixture.clone(),
                detail: format!(
                    "`{side}/Cargo.toml` declares dependencies in `{table}`, but fixture packages \
                     must have none"
                ),
            });
        }
    }
    Ok(())
}

/// Return the first dependency table in `manifest_text` that holds an entry.
fn dependency_table(manifest_text: &str) -> Option<String> {
    let table: toml::Table = toml::from_str(manifest_text).ok()?;
    if let Some(section) = first_non_empty_section(&table) {
        return Some(section);
    }
    let targets = table.get("target").and_then(toml::Value::as_table)?;
    targets.iter().find_map(|(target, value)| {
        let target_table = value.as_table()?;
        some_section(target_table).map(|section| format!("target.{target}.{section}"))
    })
}

/// The dependency tables Cargo consults, ordinary and target-specific.
const DEPENDENCY_SECTIONS: [&str; 3] = ["dependencies", "dev-dependencies", "build-dependencies"];

/// Return the first dependency section of `table` that holds an entry.
fn first_non_empty_section(table: &toml::Table) -> Option<String> { some_section(table) }

/// Return the first dependency section of `table` that holds an entry.
fn some_section(table: &toml::Table) -> Option<String> {
    DEPENDENCY_SECTIONS
        .into_iter()
        .find(|section| {
            table
                .get(*section)
                .and_then(toml::Value::as_table)
                .is_some_and(|entries| !entries.is_empty())
        })
        .map(String::from)
}
