//! Read fixtures from disk into source maps.
//!
//! A fixture's layout is fixed: `fixtures/<id>/manifest.toml`,
//! `fixtures/<id>/before/`, and `fixtures/<id>/after/`. A fixture with a
//! `sources` key in its manifest reuses another fixture's `before/` tree, which
//! is how the rejection fixtures avoid duplicating a primary fixture's sources
//! while changing one capture.
//!
//! Reading is confined to `cap_std` directory capabilities: the fixture's own
//! directory and each side root are opened through a capability after
//! `symlink_metadata` refuses symbolic links, and every path is normalized
//! into [`WorkspaceRelativePath`] before it reaches the backend. Files are read
//! as bytes and decoded as UTF-8 explicitly, so a fixture that is not valid
//! UTF-8 is a harness error rather than a lossy replacement string.

use std::collections::BTreeMap;

use camino::{Utf8Path, Utf8PathBuf};
use cap_std::fs_utf8::Dir;
use spike_contract::{Sha256Digest, WorkspaceRelativePath, model::SourceMap};

use crate::{
    fixture::{
        loader_checks::{check_dependency_free, check_fixture, ensure_safe_identifier},
        loader_sources::{RetainedCorpus, open_source_fixture, verify_root_identity_at},
        loader_tree::{
            VerifiedRoot,
            open_corpus,
            open_fixture,
            read_manifest_text,
            read_optional_side,
            read_side,
        },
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
    let corpus = open_corpus(corpus_root)?;
    load_fixture_in(&corpus, corpus_root, fixture)
}

/// Read one fixture using the retained corpus capability and identity.
///
/// A `sources` path is resolved relative to the manifest's own directory and
/// allows a test-only fixture to reuse a primary fixture's tree from another
/// root. `open_source_fixture` enforces that before the tree is opened, and
/// the corpus identity retained here is compared with the corpus root as
/// reopened for source resolution.
fn load_fixture_in(
    corpus: &VerifiedRoot,
    corpus_root: &Utf8Path,
    fixture: &str,
) -> Result<LoadedFixtureTree, HarnessError> {
    ensure_safe_identifier(fixture)?;
    verify_root_identity_at(corpus_root, &corpus.identity)?;
    let paths = FixturePaths::new(corpus_root, fixture);
    let fixture_dir = open_fixture(&corpus.dir, corpus_root, fixture)?;
    let text = read_manifest_text(&fixture_dir, &paths.manifest)?;
    let manifest = parse_manifest(&paths.manifest, &text)?;
    let before = match &manifest.sources {
        None => read_side(&fixture_dir, Side::Before, &paths.before)?,
        Some(source) => {
            let retained = RetainedCorpus {
                root: corpus_root,
                identity: &corpus.identity,
            };
            let (source_dir, source_before) =
                open_source_fixture(&paths.root, &retained, source, fixture)?;
            read_side(&source_dir, Side::Before, &source_before)?
        }
    };
    check_fixture(fixture, &manifest, &before)?;
    let digests = digests_of(&before);
    let intent = build_intent(&manifest, &digests)?;
    let metadata = build_metadata(&manifest.fixture, &manifest.recipe)?;
    let after = read_optional_side(&fixture_dir, Side::After, &paths.after)?;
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
    let corpus = open_corpus(corpus_root)?;
    let mut ids = Vec::new();
    for entry in corpus
        .dir
        .entries()
        .map_err(|error| HarnessError::read(corpus_root, error))?
    {
        let name = entry
            .map_err(|error| HarnessError::read(corpus_root, error))?
            .file_name()
            .map_err(|error| HarnessError::read(corpus_root, error))?;
        let manifest = Utf8PathBuf::from(&name).join("manifest.toml");
        match corpus.dir.symlink_metadata(manifest.as_str()) {
            Ok(_) => ids.push(name),
            Err(error)
                if error.kind() == std::io::ErrorKind::NotFound
                    || error.kind() == std::io::ErrorKind::NotADirectory => {}
            Err(error) => {
                return Err(HarnessError::read(
                    corpus_root.join(&name).join("manifest.toml"),
                    error,
                ));
            }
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
        .map(|id| load_fixture_in(&corpus, corpus_root, id))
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
/// Returns [`HarnessError::Read`] for an unreadable directory or file, and
/// [`HarnessError::Inconsistent`] when the tree root or an entry is a symbolic
/// link.
pub fn load_before(corpus_root: &Utf8Path, fixture: &str) -> Result<SourceMap, HarnessError> {
    let (paths, fixture_dir) = open_fixture_paths(corpus_root, fixture)?;
    read_side(&fixture_dir, Side::Before, &paths.before)
}

/// Read the `after/` tree of `fixture` under `corpus_root`.
///
/// # Errors
///
/// Returns [`HarnessError::Read`] for an unreadable directory or file, and
/// [`HarnessError::Inconsistent`] when the tree root or an entry is a symbolic
/// link.
pub fn load_after(
    corpus_root: &Utf8Path,
    fixture: &str,
) -> Result<Option<SourceMap>, HarnessError> {
    let (paths, fixture_dir) = open_fixture_paths(corpus_root, fixture)?;
    read_optional_side(&fixture_dir, Side::After, &paths.after)
}

/// Open the corpus and the named fixture, returning its paths and capability.
fn open_fixture_paths(
    corpus_root: &Utf8Path,
    fixture: &str,
) -> Result<(FixturePaths, Dir), HarnessError> {
    ensure_safe_identifier(fixture)?;
    let paths = FixturePaths::new(corpus_root, fixture);
    let corpus = open_corpus(corpus_root)?;
    let fixture_dir = open_fixture(&corpus.dir, corpus_root, fixture)?;
    Ok((paths, fixture_dir))
}

/// Return every file's digest, keyed by path.
fn digests_of(sources: &SourceMap) -> BTreeMap<WorkspaceRelativePath, Sha256Digest> {
    sources
        .iter()
        .map(|(path, text)| (path.clone(), Sha256Digest::of_bytes(text.as_bytes())))
        .collect()
}

#[cfg(test)]
#[path = "loader_tests.rs"]
pub(crate) mod tests;
