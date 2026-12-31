//! Fixture identity, source-root and declared-file checks for [`super::loader`].
//!
//! Split from the loader so both files stay within the repository's file-size
//! budget. These checks run before a fixture is compiled: the identifier must
//! be one safe path component matching its directory, a manifest `sources`
//! target must lie in an authorized fixture root, and the `before/` tree must
//! hold exactly the manifest's declared files.

use camino::{Utf8Component, Utf8Path, Utf8PathBuf};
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
    check_declared_files(manifest, before)?;
    check_no_undeclared_files(manifest, before)
}

/// Refuse a fixture identifier that is not one safe path component.
///
/// # Errors
///
/// Returns [`HarnessError::Inconsistent`] naming the identifier when it is
/// empty, starts with `.`, or contains a path separator, `:` or whitespace.
pub(super) fn ensure_safe_identifier(fixture: &str) -> Result<(), HarnessError> {
    if is_safe_identifier(fixture) {
        Ok(())
    } else {
        Err(HarnessError::Inconsistent {
            fixture: String::from(fixture),
            detail: format!("fixture identifier `{fixture}` must be a safe component"),
        })
    }
}

/// Report whether `identifier` is a single safe path component.
pub(super) fn is_safe_identifier(identifier: &str) -> bool {
    !identifier.is_empty()
        && !identifier.starts_with('.')
        && !identifier.contains(['/', '\\', ':', '\0'])
        && !identifier.chars().any(char::is_whitespace)
}

/// Check that every declared file exists in the `before/` tree.
fn check_declared_files(manifest: &Manifest, before: &SourceMap) -> Result<(), HarnessError> {
    for declared in manifest.files.keys() {
        let path =
            WorkspaceRelativePath::new(declared).map_err(|fault| HarnessError::Inconsistent {
                fixture: manifest.fixture.clone(),
                detail: format!("`{declared}` is not workspace-relative: {fault}"),
            })?;
        if !before.contains_key(&path) {
            return Err(HarnessError::Inconsistent {
                fixture: manifest.fixture.clone(),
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
fn check_no_undeclared_files(manifest: &Manifest, before: &SourceMap) -> Result<(), HarnessError> {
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
                fixture: manifest.fixture.clone(),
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
        let Some(declarations) = package_declarations(manifest_text) else {
            continue;
        };
        if let Some(table) = declarations.dependency_table {
            return Err(HarnessError::Inconsistent {
                fixture: loaded.fixture.manifest.fixture.clone(),
                detail: format!(
                    "`{side}/Cargo.toml` declares dependencies in `{table}`, but fixture packages \
                     must have none"
                ),
            });
        }
        if let Some(edition) = declarations.edition {
            return Err(HarnessError::Inconsistent {
                fixture: loaded.fixture.manifest.fixture.clone(),
                detail: format!(
                    "`{side}/Cargo.toml` uses edition `{edition}` instead of 2024, but fixture \
                     packages must use edition 2024"
                ),
            });
        }
    }
    Ok(())
}

/// Resolve a `sources` value to an authorized fixture directory.
///
/// The target must be a relative path to a real, symbolic-link-free directory
/// that is a direct child of an authorized fixture root: the requesting
/// corpus root, or the spike's primary `fixtures/` directory (which is how
/// `tests/data/own001-stale-snippet` reuses `own001-clone-only-borrow`). The
/// target must not be the requesting fixture itself.
///
/// # Errors
///
/// Returns [`HarnessError::Read`] when a path cannot be inspected and
/// [`HarnessError::Inconsistent`] when the target is not authorized.
pub(super) fn authorized_source_target(
    fixture_root: &Utf8Path,
    corpus_root: &Utf8Path,
    sources: &str,
    requested: &str,
) -> Result<Utf8PathBuf, HarnessError> {
    let relative = Utf8Path::new(sources);
    if relative.is_absolute() {
        return Err(unauthorized_sources(
            requested,
            relative,
            "it must be a relative path",
        ));
    }
    let base = canonical_path(fixture_root)?;
    let Some(target) = normalize(&base, relative) else {
        return Err(unauthorized_sources(
            requested,
            relative,
            "it escapes the filesystem root",
        ));
    };
    let canonical = canonical_path(&target)?;
    if canonical != target {
        return Err(unauthorized_sources(
            requested,
            &target,
            "it resolves through a symbolic link",
        ));
    }
    if target == base {
        return Err(unauthorized_sources(
            requested,
            &target,
            "it names the requesting fixture itself",
        ));
    }
    let metadata =
        std::fs::symlink_metadata(&target).map_err(|error| HarnessError::read(&target, error))?;
    if !metadata.is_dir() {
        return Err(unauthorized_sources(
            requested,
            &target,
            "it is not a directory",
        ));
    }
    let roots = authorized_roots(corpus_root)?;
    if !roots
        .iter()
        .any(|root| target.parent() == Some(root.as_path()))
    {
        return Err(unauthorized_sources(
            requested,
            &target,
            "it is not directly inside an authorized fixture root",
        ));
    }
    Ok(target)
}

/// Return the fixture roots a `sources` target may lie directly inside.
fn authorized_roots(corpus_root: &Utf8Path) -> Result<Vec<Utf8PathBuf>, HarnessError> {
    let mut roots = vec![canonical_path(corpus_root)?];
    if let Some(primary) = primary_fixture_root()
        && primary.exists()
    {
        let canonical = canonical_path(&primary)?;
        if !roots.contains(&canonical) {
            roots.push(canonical);
        }
    }
    Ok(roots)
}

/// Return the spike's primary `fixtures/` directory, when it can be located.
fn primary_fixture_root() -> Option<Utf8PathBuf> {
    Utf8Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Utf8Path::parent)
        .map(|spike| spike.join("fixtures"))
}

/// Return `path` with all symbolic links resolved and made absolute.
fn canonical_path(path: &Utf8Path) -> Result<Utf8PathBuf, HarnessError> {
    let canonical = std::fs::canonicalize(path).map_err(|error| HarnessError::read(path, error))?;
    Utf8PathBuf::from_path_buf(canonical).map_err(|raw| HarnessError::Inconsistent {
        fixture: String::from(raw.to_string_lossy()),
        detail: String::from("the canonical path is not UTF-8"),
    })
}

/// Apply `relative` to `base`, resolving `.` and `..` lexically.
fn normalize(base: &Utf8Path, relative: &Utf8Path) -> Option<Utf8PathBuf> {
    let mut path = base.to_path_buf();
    for component in relative.components() {
        match component {
            Utf8Component::CurDir => {}
            Utf8Component::ParentDir => {
                if !path.pop() {
                    return None;
                }
            }
            Utf8Component::Normal(part) => path.push(part),
            Utf8Component::Prefix(_) | Utf8Component::RootDir => return None,
        }
    }
    Some(path)
}

/// Build the refusal for a `sources` target that is not an authorized fixture.
pub(super) fn unauthorized_sources(
    requested: &str,
    target: &Utf8Path,
    reason: &str,
) -> HarnessError {
    HarnessError::Inconsistent {
        fixture: String::from(requested),
        detail: format!(
            "`sources` target `{target}` is not an authorized fixture directory: {reason}"
        ),
    }
}

/// The package facts a fixture's `Cargo.toml` must state.
///
/// Cargo reads a fixture manifest only through this view, so the dependency
/// and edition checks share one parse of the TOML document.
struct PackageDeclarations {
    dependency_table: Option<String>,
    edition: Option<String>,
}

/// Parse the fixture `Cargo.toml` into the facts the checks inspect.
fn package_declarations(manifest_text: &str) -> Option<PackageDeclarations> {
    let table: toml::Table = toml::from_str(manifest_text).ok()?;
    let dependency_table = some_section(&table).or_else(|| target_dependency(&table));
    Some(PackageDeclarations {
        dependency_table,
        edition: non_2024_edition(&table),
    })
}

/// Return the first dependency table below any `[target.*]` table.
fn target_dependency(table: &toml::Table) -> Option<String> {
    let targets = table.get("target").and_then(toml::Value::as_table)?;
    targets.iter().find_map(|(target, value)| {
        let target_table = value.as_table()?;
        some_section(target_table).map(|section| format!("target.{target}.{section}"))
    })
}

/// Return the package edition when it is not 2024.
fn non_2024_edition(table: &toml::Table) -> Option<String> {
    let package = table.get("package")?.as_table()?;
    let edition = package
        .get("edition")
        .and_then(toml::Value::as_str)
        .unwrap_or("<unset>");
    (edition != "2024").then(|| String::from(edition))
}

/// The dependency tables Cargo consults, ordinary and target-specific.
///
/// Cargo accepts the underscore spellings `dev_dependencies` and
/// `build_dependencies` for editions before 2024, so both spellings are
/// refused here instead of relying on the edition guard alone.
const DEPENDENCY_SECTIONS: [&str; 5] = [
    "dependencies",
    "dev-dependencies",
    "build-dependencies",
    "dev_dependencies",
    "build_dependencies",
];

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

#[cfg(test)]
#[path = "loader_checks_tests.rs"]
mod tests;
