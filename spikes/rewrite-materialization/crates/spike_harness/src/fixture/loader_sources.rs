//! Authorized `sources` roots and capability-safe target opening.
//!
//! A manifest's `sources` key may reuse another fixture's `before/` tree from
//! the requesting corpus root or the spike's primary `fixtures/` directory.
//! Each root's capability and captured identity are retained through selection
//! and the target open, which is checked relative to the retained capability.

use camino::{Utf8Component, Utf8Path, Utf8PathBuf};
use cap_std::fs_utf8::Dir;

use crate::{
    fixture::{
        loader::Side,
        loader_checks::is_safe_identifier,
        loader_tree::{
            RootIdentity,
            VerifiedRoot,
            open_authorized_root,
            open_corpus,
            read_manifest_text,
            same_directory,
        },
        manifest::{Manifest, parse_manifest},
    },
    spike_error::HarnessError,
};

/// The requesting corpus root retained across fixture loading.
pub(super) struct RetainedCorpus<'a> {
    /// The corpus root path used for target resolution.
    pub(super) root: &'a Utf8Path,
    /// The identity captured before the requesting fixture was opened.
    pub(super) identity: &'a RootIdentity,
}

/// Resolve a `sources` value to an authorized fixture directory.
///
/// The target must be a relative, link-free direct child of the requesting
/// corpus root or the primary `fixtures/` directory (which is how
/// `tests/data/own001-stale-snippet` reuses `own001-clone-only-borrow`), and
/// must not be the requesting fixture itself. The returned [`SourceTarget`]
/// names one entry under that root for opening through the root capability.
///
/// # Errors
///
/// Returns [`HarnessError::Read`] when a path cannot be inspected and
/// [`HarnessError::Inconsistent`] when the target is not authorized.
pub(super) fn authorized_source_target(
    fixture_root: &Utf8Path,
    corpus: &RetainedCorpus<'_>,
    sources: &str,
    requested: &str,
) -> Result<SourceTarget, HarnessError> {
    let primary = primary_fixture_root();
    let roots = open_authorized_roots(corpus.root, corpus.identity, primary.as_deref())?;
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
    let Some(name) = target.file_name() else {
        return Err(unauthorized_sources(requested, &target, "it has no name"));
    };
    let Some(root) = select_authorized_root(roots, &target) else {
        return Err(unauthorized_sources(
            requested,
            &target,
            "it is not directly inside an authorized fixture root",
        ));
    };
    Ok(SourceTarget {
        root_dir: root.dir,
        name: String::from(name),
        path: target,
    })
}

/// An authorized fixture root whose capability and identity are retained.
///
/// The root is captured and opened before target selection, so selection uses
/// the retained directory capability rather than a path that can be
/// redirected afterwards.
#[derive(Debug)]
pub(super) struct AuthorizedRoot {
    /// The canonicalized root path used to match `sources` targets.
    path: Utf8PathBuf,
    /// The verified capability of the root as selected.
    dir: Dir,
}

/// Open and verify each candidate root before selecting a `sources` target.
///
/// The corpus root is reopened and required to keep the identity captured by
/// the loader before the requesting fixture was opened, so a corpus root
/// replaced before source resolution is refused. The primary `fixtures/` root
/// is opened, captured and verified the same way.
pub(super) fn open_authorized_roots(
    corpus_root: &Utf8Path,
    corpus: &RootIdentity,
    primary: Option<&Utf8Path>,
) -> Result<Vec<AuthorizedRoot>, HarnessError> {
    let corpus_head = open_corpus(corpus_root)?;
    if corpus_head.identity != *corpus {
        return Err(HarnessError::Inconsistent {
            fixture: String::from(corpus_root.as_str()),
            detail: format!("`{corpus_root}` changed while its fixture loaded"),
        });
    }
    let mut roots = vec![finish_authorized_root(corpus_root, corpus_head)?];
    if let Some(primary_root) = primary {
        match open_authorized_root(primary_root) {
            Ok(opened) => roots.push(finish_authorized_root(primary_root, opened)?),
            Err(HarnessError::Read { source, .. })
                if source.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
    }
    Ok(roots)
}

/// Canonicalize an opened root and require the path to keep its identity.
///
/// The capability stays open while the path is checked, so its identity
/// cannot be released and reused by a replacement before selection.
fn finish_authorized_root(
    candidate: &Utf8Path,
    opened: VerifiedRoot,
) -> Result<AuthorizedRoot, HarnessError> {
    let path = canonical_path(candidate)?;
    verify_root_identity_at(&path, &opened.identity)?;
    Ok(AuthorizedRoot {
        path,
        dir: opened.dir,
    })
}

/// Verify that `path` still resolves to the retained `identity`.
pub(super) fn verify_root_identity_at(
    path: &Utf8Path,
    identity: &RootIdentity,
) -> Result<(), HarnessError> {
    let metadata =
        std::fs::symlink_metadata(path).map_err(|error| HarnessError::read(path, error))?;
    if !identity.matches_std_metadata(&metadata) {
        return Err(HarnessError::Inconsistent {
            fixture: String::from(path.as_str()),
            detail: format!("`{path}` changed after it was authorized"),
        });
    }
    Ok(())
}

/// Select the retained root that directly contains `target`.
pub(super) fn select_authorized_root(
    roots: Vec<AuthorizedRoot>,
    target: &Utf8Path,
) -> Option<AuthorizedRoot> {
    roots
        .into_iter()
        .find(|root| target.parent() == Some(root.path.as_path()))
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

/// A `sources` target resolved to one entry of an authorized fixture root.
///
/// The caller opens the named entry relative to the retained root capability
/// and verifies the opened capability against the inspected entry, so the
/// authorization stays valid if the entry is replaced while the open is in
/// progress.
pub(super) struct SourceTarget {
    /// The retained capability of the verified authorized root.
    pub(super) root_dir: Dir,
    /// The target's single entry name under `root`.
    pub(super) name: String,
    /// The target's full path, for diagnostics.
    pub(super) path: Utf8PathBuf,
}

/// Open the fixture directory named by a manifest's `sources` key.
///
/// The key must name another fixture directory: a relative path whose target
/// is reached without symbolic links, holds a `manifest.toml` declaring the
/// target directory's own identifier. The returned tuple carries the target
/// capability and the target's `before/` path.
///
/// # Errors
///
/// Returns [`HarnessError::Inconsistent`] when the target is not an
/// authorized fixture directory, and [`HarnessError::Read`] or
/// [`HarnessError::Manifest`] when it cannot be read or parsed.
pub(super) fn open_source_fixture(
    fixture_root: &Utf8Path,
    corpus: &RetainedCorpus<'_>,
    sources: &str,
    requested: &str,
) -> Result<(Dir, Utf8PathBuf), HarnessError> {
    let target = authorized_source_target(fixture_root, corpus, sources, requested)?;
    if !is_safe_identifier(&target.name) {
        return Err(unauthorized_sources(
            requested,
            &target.path,
            "its name is not a safe fixture identifier",
        ));
    }
    let target_dir = open_authorized_target(&target.root_dir, &target, requested)?;
    let manifest_path = target.path.join("manifest.toml");
    ensure_fixture_manifest(&target_dir, &manifest_path, requested, &target.path)?;
    let text = read_manifest_text(&target_dir, &manifest_path)?;
    let manifest: Manifest = parse_manifest(&manifest_path, &text)?;
    if manifest.fixture != target.name {
        return Err(unauthorized_sources(
            requested,
            &target.path,
            "its manifest does not declare that directory's identifier",
        ));
    }
    Ok((target_dir, target.path.join(Side::Before.directory())))
}

/// Open `target` relative to its authorized root and verify the opened
/// capability is the directory that was inspected by name.
///
/// Opening through the root capability keeps resolution beneath that root,
/// and comparing the inspected entry's identity with the opened directory and
/// then with the name again refuses a target swapped while the open was in
/// flight.
fn open_authorized_target(
    root_dir: &Dir,
    target: &SourceTarget,
    requested: &str,
) -> Result<Dir, HarnessError> {
    let inspected = inspect_target(root_dir, target, requested)?;
    open_inspected(root_dir, target, &inspected, requested)
}

/// Inspect the authorized target entry without following a symbolic link.
pub(super) fn inspect_target(
    root_dir: &Dir,
    target: &SourceTarget,
    requested: &str,
) -> Result<cap_std::fs::Metadata, HarnessError> {
    let inspected = root_dir
        .symlink_metadata(&target.name)
        .map_err(|error| HarnessError::read(&target.path, error))?;
    if inspected.file_type().is_symlink() {
        return Err(unauthorized_sources(
            requested,
            &target.path,
            "it resolved to a symbolic link",
        ));
    }
    if !inspected.is_dir() {
        return Err(unauthorized_sources(
            requested,
            &target.path,
            "it is not a directory",
        ));
    }
    Ok(inspected)
}

/// Open the previously inspected target and verify its identity survived.
pub(super) fn open_inspected(
    root_dir: &Dir,
    target: &SourceTarget,
    inspected: &cap_std::fs::Metadata,
    requested: &str,
) -> Result<Dir, HarnessError> {
    let opened = root_dir
        .open_dir(&target.name)
        .map_err(|error| HarnessError::read(&target.path, error))?;
    let opened_metadata = opened
        .dir_metadata()
        .map_err(|error| HarnessError::read(&target.path, error))?;
    if !same_directory(inspected, &opened_metadata) {
        return Err(unauthorized_sources(
            requested,
            &target.path,
            "it changed while it was being opened",
        ));
    }
    let current = root_dir
        .symlink_metadata(&target.name)
        .map_err(|error| HarnessError::read(&target.path, error))?;
    if !same_directory(&opened_metadata, &current) {
        return Err(unauthorized_sources(
            requested,
            &target.path,
            "it changed while it was being opened",
        ));
    }
    Ok(opened)
}

/// Check that `target` holds a regular `manifest.toml`.
fn ensure_fixture_manifest(
    target_dir: &Dir,
    manifest_path: &Utf8Path,
    requested: &str,
    target: &Utf8Path,
) -> Result<(), HarnessError> {
    match target_dir.symlink_metadata("manifest.toml") {
        Ok(metadata) if metadata.file_type().is_symlink() => Err(unauthorized_sources(
            requested,
            target,
            "its `manifest.toml` is a symbolic link",
        )),
        Ok(metadata) if metadata.is_file() => Ok(()),
        Ok(_) => Err(unauthorized_sources(
            requested,
            target,
            "its `manifest.toml` is not a regular file",
        )),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Err(unauthorized_sources(
            requested,
            target,
            "it holds no `manifest.toml`",
        )),
        Err(error) => Err(HarnessError::read(manifest_path, error)),
    }
}

#[cfg(test)]
#[path = "loader_sources_tests.rs"]
mod tests;
