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

use std::collections::BTreeMap;

use camino::{Utf8Path, Utf8PathBuf};
use cap_std::{ambient_authority, fs_utf8::Dir};
use spike_contract::{Sha256Digest, WorkspaceRelativePath, model::SourceMap};

use crate::{
    fixture::manifest::{LoadedFixture, Manifest, build_intent, build_metadata, parse_manifest},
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
    let before_root = match &manifest.sources {
        None => paths.before.clone(),
        Some(source) => corpus_root.join(source).join(Side::Before.directory()),
    };
    let before = read_tree(&before_root)?;
    check_declared_files(fixture, &manifest, &before)?;
    let digests = digests_of(&before);
    let intent = build_intent(&manifest, &digests)?;
    let metadata = build_metadata(&manifest.fixture, &manifest.recipe)?;
    let after = read_optional_tree(&paths.after)?;
    Ok(LoadedFixtureTree {
        fixture: LoadedFixture {
            manifest,
            intent,
            metadata,
        },
        before,
        after,
    })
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

/// Check that every declared digest matches a file the `before/` tree holds,
/// and that no declared file is missing.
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

/// Return every file's digest, keyed by path.
fn digests_of(sources: &SourceMap) -> BTreeMap<WorkspaceRelativePath, Sha256Digest> {
    sources
        .iter()
        .map(|(path, text)| (path.clone(), Sha256Digest::of_bytes(text.as_bytes())))
        .collect()
}

/// Read a directory tree into a source map, sorted by path.
fn read_tree(root: &Utf8Path) -> Result<SourceMap, HarnessError> {
    let mut sources = SourceMap::new();
    collect_files(root, root, &mut sources)?;
    Ok(sources)
}

/// Read `root` if it exists, returning `None` when it does not.
fn read_optional_tree(root: &Utf8Path) -> Result<Option<SourceMap>, HarnessError> {
    if root.exists() {
        read_tree(root).map(Some)
    } else {
        Ok(None)
    }
}

/// Walk `directory`, inserting every regular file's text into `sources`.
///
/// The path recorded is relative to `base`, which is the tree root, so a
/// fixture's files are named `src/lib.rs` rather than by host path. Only
/// `.rs`, `Cargo.toml`, and `README.md` are collected: a fixture is a Cargo
/// package, and anything else is either build output or an editor file.
fn collect_files(
    base: &Utf8Path,
    directory: &Utf8Path,
    sources: &mut SourceMap,
) -> Result<(), HarnessError> {
    let handle = Dir::open_ambient_dir(directory, ambient_authority())
        .map_err(|error| HarnessError::read(directory, error))?;
    let mut names = Vec::new();
    for entry in handle
        .entries()
        .map_err(|error| HarnessError::read(directory, error))?
    {
        names.push(
            entry
                .map_err(|error| HarnessError::read(directory, error))?
                .file_name()
                .map_err(|error| HarnessError::read(directory, error))?,
        );
    }
    names.sort();
    for name in names {
        let child = directory.join(&name);
        if child.is_dir() {
            collect_files(base, &child, sources)?;
        } else if is_fixture_file(&name) {
            let relative =
                child
                    .strip_prefix(base)
                    .map_err(|error| HarnessError::Inconsistent {
                        fixture: String::from(directory.as_str()),
                        detail: format!("cannot relativize `{child}`: {error}"),
                    })?;
            let path = WorkspaceRelativePath::new(relative.as_str().replace('\\', "/")).map_err(
                |fault| HarnessError::Inconsistent {
                    fixture: String::from(base.as_str()),
                    detail: format!("`{relative}` is not workspace-relative: {fault}"),
                },
            )?;
            let text = read_text(&child)?;
            sources.insert(path, text);
        }
    }
    Ok(())
}

/// Return whether `name` is a file a fixture records.
fn is_fixture_file(name: &str) -> bool {
    // Extension comparison is case-insensitive so a `.RS` file on a
    // case-insensitive filesystem is still read.
    name.to_ascii_lowercase().ends_with(".rs") || name == "Cargo.toml"
}

/// Read one file as UTF-8 text.
fn read_text(path: &Utf8Path) -> Result<String, HarnessError> {
    let bytes = std::fs::read(path).map_err(|error| HarnessError::read(path, error))?;
    String::from_utf8(bytes).map_err(|error| HarnessError::Inconsistent {
        fixture: String::from(path.as_str()),
        detail: format!("the file is not valid UTF-8: {error}"),
    })
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    /// Build a temporary corpus holding one fixture with `before/` and
    /// `after/` trees.
    fn corpus() -> tempfile::TempDir {
        let root = tempfile::tempdir().expect("a temporary directory must be creatable");
        let fixture = root.path().join("own001-clone-only-borrow");
        fs::create_dir_all(fixture.join("before/src")).expect("the tree must be creatable");
        fs::create_dir_all(fixture.join("after/src")).expect("the tree must be creatable");
        let source = "fn main() {}\n";
        fs::write(fixture.join("before/src/lib.rs"), source).expect("the file must be writable");
        fs::write(fixture.join("after/src/lib.rs"), source).expect("the file must be writable");
        fs::write(
            fixture.join("before/Cargo.toml"),
            "[package]\nname = \"own001\"\n",
        )
        .expect("the manifest must be writable");
        fs::write(
            fixture.join("after/Cargo.toml"),
            "[package]\nname = \"own001\"\n",
        )
        .expect("the manifest must be writable");
        let digest = Sha256Digest::of_bytes(source.as_bytes());
        fs::write(
            fixture.join("manifest.toml"),
            format!(
                concat!(
                    "fixture = \"own001-clone-only-borrow\"\n",
                    "compiler_identity = \"57d06900f\"\n",
                    "line_endings = \"lf\"\n",
                    "\n[recipe]\n",
                    "kind = \"ownership.clone_only_used_by_borrow\"\n",
                    "version = 1\n",
                    "confidence = \"review_required\"\n",
                    "checker_requirement = \"nll\"\n",
                    "may_change = [\"allocation\"]\n",
                    "signature_change = \"none\"\n",
                    "\n[files]\n",
                    "\"src/lib.rs\" = \"{digest}\"\n",
                    "\n[expect]\n",
                    "kind = \"success\"\n",
                    "edits = []\n",
                    "compiles = []\n",
                ),
                digest = digest
            ),
        )
        .expect("the manifest must be writable");
        root
    }

    fn root_of(directory: &tempfile::TempDir) -> Utf8PathBuf {
        Utf8PathBuf::from_path_buf(directory.path().to_path_buf())
            .expect("the temporary path must be UTF-8")
    }

    #[test]
    fn a_fixture_tree_is_read_into_a_source_map() {
        let directory = corpus();
        let root = root_of(&directory);
        let loaded =
            load_fixture(&root, "own001-clone-only-borrow").expect("the fixture must load");
        assert_eq!(
            loaded.before.len(),
            2,
            "both the source and the manifest must be read"
        );
        assert!(
            loaded
                .before
                .contains_key(&WorkspaceRelativePath::new("src/lib.rs").expect("valid")),
            "the source must be keyed by its workspace-relative path"
        );
        assert!(loaded.after.is_some(), "the after tree must be read");
    }

    #[test]
    fn a_manifest_declaring_a_missing_file_is_refused() {
        let directory = corpus();
        let root = root_of(&directory);
        let manifest_path = root.join("own001-clone-only-borrow/manifest.toml");
        let text = fs::read_to_string(&manifest_path).expect("the manifest must be readable");
        fs::write(
            &manifest_path,
            text.replace("\"src/lib.rs\"", "\"src/missing.rs\""),
        )
        .expect("the manifest must be writable");
        let violation = load_fixture(&root, "own001-clone-only-borrow")
            .expect_err("a declared missing file must be refused");
        assert!(
            violation.to_string().contains("src/missing.rs"),
            "the refusal must name the path, got {violation}"
        );
    }

    #[test]
    fn a_fixture_without_an_after_tree_still_loads() {
        let directory = corpus();
        let root = root_of(&directory);
        fs::remove_dir_all(root.join("own001-clone-only-borrow/after"))
            .expect("the after tree must be removable");
        let loaded = load_fixture(&root, "own001-clone-only-borrow")
            .expect("a rejection fixture need not have an after tree");
        assert!(loaded.after.is_none(), "the after tree must be absent");
    }

    #[test]
    fn the_corpus_lists_only_directories_with_a_manifest() {
        let directory = corpus();
        let root = root_of(&directory);
        fs::create_dir_all(root.join("shared")).expect("a support directory must be creatable");
        let corpus = load_corpus(&root).expect("the corpus must load");
        assert_eq!(
            corpus.fixtures.len(),
            1,
            "a directory without a manifest is not a fixture"
        );
        assert_eq!(
            corpus.success_fixtures(),
            ["own001-clone-only-borrow"],
            "the success fixture must be listed"
        );
    }

    #[test]
    fn the_sides_name_their_directories() {
        assert_eq!(Side::Before.directory(), "before", "before");
        assert_eq!(Side::After.directory(), "after", "after");
    }
}
