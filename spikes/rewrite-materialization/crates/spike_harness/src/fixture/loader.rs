//! Read fixtures from disk into source maps.
//!
//! A fixture's layout is fixed: `fixtures/<id>/manifest.toml`,
//! `fixtures/<id>/before/`, and `fixtures/<id>/after/`. A fixture with a
//! `sources` key in its manifest reuses another fixture's `before/` tree, which
//! is how the rejection fixtures avoid duplicating a primary fixture's sources
//! while changing one capture.
//!
//! Reading is confined to `cap_std`'s capability-owned directory rather than
//! `std::fs`, and every path is normalized into
//! [`WorkspaceRelativePath`] before it reaches the backend. Files are read as
//! bytes and decoded as UTF-8 explicitly, so a fixture that is not valid UTF-8
//! is a harness error rather than a lossy replacement string.

use std::{collections::BTreeMap, io::Read as _};

use camino::{Utf8Path, Utf8PathBuf};
use cap_std::{ambient_authority, fs_utf8::Dir};
use spike_contract::{Sha256Digest, WorkspaceRelativePath, model::SourceMap};

use crate::{
    fixture::{
        loader_checks::{check_dependency_free, check_fixture},
        manifest::{LoadedFixture, build_intent, build_metadata, parse_manifest},
    },
    spike_error::HarnessError,
};

/// Which side of a fixture a source map came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// The input every backend materializes from.
    Before,
    /// The hand-authored expected output.
    After,
}

impl Side {
    /// Return the directory name for this side.
    #[must_use]
    pub const fn directory(self) -> &'static str {
        match self {
            Self::Before => "before",
            Self::After => "after",
        }
    }
}

/// The on-disk locations of one fixture.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FixturePaths {
    /// The fixture's directory.
    pub root: Utf8PathBuf,
    /// The manifest's path.
    pub manifest: Utf8PathBuf,
    /// Where the `before/` tree is, which may belong to another fixture.
    pub before: Utf8PathBuf,
    /// The fixture's own `after/` tree.
    pub after: Utf8PathBuf,
}

impl FixturePaths {
    /// Resolve a fixture by identifier under `corpus_root`.
    ///
    /// The `before/` location is resolved after the manifest is read, because
    /// a fixture may delegate it to another one; this constructor therefore
    /// points `before` at the fixture's own directory and
    /// [`load_fixture`] corrects it.
    #[must_use]
    pub fn new(corpus_root: &Utf8Path, fixture: &str) -> Self {
        let root = corpus_root.join(fixture);
        Self {
            manifest: root.join("manifest.toml"),
            before: root.join(Side::Before.directory()),
            after: root.join(Side::After.directory()),
            root,
        }
    }
}

/// A fixture's manifest, intent, metadata, and both source trees.
#[derive(Clone, Debug)]
pub struct LoadedFixtureTree {
    /// The parsed manifest and the intent built from it.
    pub fixture: LoadedFixture,
    /// The manifest's raw text, for the corpus digest.
    pub manifest_text: String,
    /// The input source map.
    pub before: SourceMap,
    /// The expected output source map, when the fixture has one.
    pub after: Option<SourceMap>,
}

/// Read one fixture, resolving its `before/` tree through `corpus_root`.
///
/// # Errors
///
/// Returns [`HarnessError::Read`] for an unreadable file or directory, and the
/// manifest errors [`parse_manifest`] and [`build_intent`] raise.
pub fn load_fixture(
    corpus_root: &Utf8Path,
    fixture: &str,
) -> Result<LoadedFixtureTree, HarnessError> {
    let paths = FixturePaths::new(corpus_root, fixture);
    let text = read_text(&paths.manifest)?;
    let manifest = parse_manifest(&paths.manifest, &text)?;
    // A `sources` path is resolved relative to the manifest's own directory,
    // which is the natural reading of a path inside a file, and allows a
    // test-only fixture to reuse a primary fixture's tree from another root.
    let before_root = match &manifest.sources {
        None => paths.before.clone(),
        Some(source) => paths.root.join(source).join(Side::Before.directory()),
    };
    let before = read_tree(&before_root)?;
    check_fixture(fixture, &manifest, &before)?;
    let digests = digests_of(&before);
    let intent = build_intent(&manifest, &digests)?;
    let metadata = build_metadata(&manifest.fixture, &manifest.recipe)?;
    let after = read_optional_tree(&paths.after)?;
    let loaded = LoadedFixtureTree {
        fixture: LoadedFixture {
            manifest,
            intent,
            metadata,
        },
        manifest_text: text,
        before,
        after,
    };
    check_dependency_free(&loaded)?;
    Ok(loaded)
}

/// Read every fixture in `corpus_root`, in directory-name order.
///
/// A directory without a `manifest.toml` is not a fixture and is skipped, so a
/// shared support directory can live alongside them.
///
/// # Errors
///
/// Propagates [`load_fixture`]'s errors.
pub fn load_corpus(corpus_root: &Utf8Path) -> Result<LoadedCorpus, HarnessError> {
    let directory = Dir::open_ambient_dir(corpus_root, ambient_authority())
        .map_err(|error| HarnessError::read(corpus_root, error))?;
    let mut ids = Vec::new();
    for entry in directory
        .entries()
        .map_err(|error| HarnessError::read(corpus_root, error))?
    {
        let name = entry
            .map_err(|error| HarnessError::read(corpus_root, error))?
            .file_name()
            .map_err(|error| HarnessError::read(corpus_root, error))?;
        if corpus_root.join(&name).join("manifest.toml").exists() {
            ids.push(name);
        }
    }
    ids.sort();
    if ids.is_empty() {
        return Err(HarnessError::Inconsistent {
            fixture: String::from(corpus_root.as_str()),
            detail: String::from("the corpus holds no fixture directories with a `manifest.toml`"),
        });
    }
    let fixtures = ids
        .iter()
        .map(|id| load_fixture(corpus_root, id))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(LoadedCorpus { fixtures })
}

/// Every fixture in a corpus, in directory-name order.
#[derive(Clone, Debug)]
pub struct LoadedCorpus {
    /// The fixtures, sorted by identifier.
    pub fixtures: Vec<LoadedFixtureTree>,
}

impl LoadedCorpus {
    /// Return the fixture named `fixture`, if the corpus holds it.
    #[must_use]
    pub fn fixture(&self, fixture: &str) -> Option<&LoadedFixtureTree> {
        self.fixtures
            .iter()
            .find(|loaded| loaded.fixture.manifest.fixture == fixture)
    }

    /// Return the identifiers of the fixtures that expect a successful plan.
    #[must_use]
    pub fn success_fixtures(&self) -> Vec<&str> {
        self.fixtures
            .iter()
            .filter(|loaded| {
                matches!(
                    loaded.fixture.manifest.expect,
                    crate::fixture::manifest::Expectation::Success { .. }
                )
            })
            .map(|loaded| loaded.fixture.manifest.fixture.as_str())
            .collect()
    }
}

/// Read the `before/` tree of `fixture` under `corpus_root`.
///
/// # Errors
///
/// Returns [`HarnessError::Read`] for an unreadable directory or file.
pub fn load_before(corpus_root: &Utf8Path, fixture: &str) -> Result<SourceMap, HarnessError> {
    read_tree(&FixturePaths::new(corpus_root, fixture).before)
}

/// Read the `after/` tree of `fixture` under `corpus_root`.
///
/// # Errors
///
/// Returns [`HarnessError::Read`] for an unreadable directory or file.
pub fn load_after(
    corpus_root: &Utf8Path,
    fixture: &str,
) -> Result<Option<SourceMap>, HarnessError> {
    read_optional_tree(&FixturePaths::new(corpus_root, fixture).after)
}

/// Return every file's digest, keyed by path.
fn digests_of(sources: &SourceMap) -> BTreeMap<WorkspaceRelativePath, Sha256Digest> {
    sources
        .iter()
        .map(|(path, text)| (path.clone(), Sha256Digest::of_bytes(text.as_bytes())))
        .collect()
}

/// Read `root` if it exists, returning `None` when it does not.
fn read_optional_tree(root: &Utf8Path) -> Result<Option<SourceMap>, HarnessError> {
    if root.exists() {
        read_tree(root).map(Some)
    } else {
        Ok(None)
    }
}

/// Walk `root` through its directory capability, inserting every file's text
/// into `sources`.
///
/// The root directory is opened once with ambient authority, and every
/// descendant is opened relative to its parent capability. No path is
/// resolved from the host root, each entry is inspected with
/// `symlink_metadata`, and symbolic links are refused before opening, so a
/// fixture cannot read outside its source tree.
fn read_tree(root: &Utf8Path) -> Result<SourceMap, HarnessError> {
    let handle = Dir::open_ambient_dir(root, ambient_authority())
        .map_err(|error| HarnessError::read(root, error))?;
    let mut sources = SourceMap::new();
    collect_files(root, &handle, "", &mut sources)?;
    Ok(sources)
}

/// Collect entries of `directory` (a capability relative to `root`) into
/// `sources`.
fn collect_files(
    root: &Utf8Path,
    directory: &Dir,
    relative: &str,
    sources: &mut SourceMap,
) -> Result<(), HarnessError> {
    let mut names = Vec::new();
    for entry in directory
        .entries()
        .map_err(|error| HarnessError::read(root, error))?
    {
        names.push(
            entry
                .map_err(|error| HarnessError::read(root, error))?
                .file_name()
                .map_err(|error| HarnessError::read(root, error))?,
        );
    }
    names.sort();
    for name in names {
        let child = join_relative(relative, &name);
        let metadata = directory
            .symlink_metadata(&name)
            .map_err(|error| HarnessError::read(root.join(&child), error))?;
        if metadata.file_type().is_symlink() {
            return Err(HarnessError::Inconsistent {
                fixture: String::from(root.as_str()),
                detail: format!(
                    "`{}` is a symbolic link, which fixtures refuse",
                    root.join(&child)
                ),
            });
        }
        if metadata.is_dir() {
            let handle = directory
                .open_dir(&name)
                .map_err(|error| HarnessError::read(root.join(&child), error))?;
            collect_files(root, &handle, &child, sources)?;
        } else if is_fixture_file(&name) {
            let path =
                WorkspaceRelativePath::new(&child).map_err(|fault| HarnessError::Inconsistent {
                    fixture: String::from(root.as_str()),
                    detail: format!("`{child}` is not workspace-relative: {fault}"),
                })?;
            let text = directory
                .read_to_string(&name)
                .map_err(|error| HarnessError::read(root.join(&child), error))?;
            sources.insert(path, text);
        }
    }
    Ok(())
}

/// Join a relative directory and a child name into a `/`-separated path.
fn join_relative(parent: &str, name: &str) -> String {
    if parent.is_empty() {
        String::from(name)
    } else {
        format!("{parent}/{name}")
    }
}

/// Return whether `name` is a file a fixture records.
fn is_fixture_file(name: &str) -> bool {
    // Extension comparison is case-insensitive so a `.RS` file on a
    // case-insensitive filesystem is still read.
    name.to_ascii_lowercase().ends_with(".rs") || name == "Cargo.toml"
}

/// Read one file as UTF-8 text through its parent directory capability.
fn read_text(path: &Utf8Path) -> Result<String, HarnessError> {
    let bytes = read_manifest_bytes(path)?;
    String::from_utf8(bytes).map_err(|error| HarnessError::Inconsistent {
        fixture: String::from(path.as_str()),
        detail: format!("the file is not valid UTF-8: {error}"),
    })
}

/// Read the manifest file through its parent directory capability, refusing
/// a symbolic manifest so it cannot point outside the fixture directory.
fn read_manifest_bytes(path: &Utf8Path) -> Result<Vec<u8>, HarnessError> {
    let Some(parent) = path.parent() else {
        return Err(HarnessError::read(path, std::io::Error::other("no parent")));
    };
    let name = path.file_name().unwrap_or(path.as_str());
    let directory = Dir::open_ambient_dir(parent, ambient_authority())
        .map_err(|e| HarnessError::read(path, e))?;
    let metadata = directory
        .symlink_metadata(name)
        .map_err(|error| HarnessError::read(path, error))?;
    if metadata.file_type().is_symlink() {
        return Err(HarnessError::Inconsistent {
            fixture: String::from(path.as_str()),
            detail: String::from("the manifest is a symbolic link, which fixtures refuse"),
        });
    }
    let mut bytes = Vec::new();
    directory
        .open(name)
        .and_then(|mut file| file.read_to_end(&mut bytes))
        .map_err(|error| HarnessError::read(path, error))?;
    Ok(bytes)
}

#[cfg(test)]
#[path = "loader_tests.rs"]
mod tests;
