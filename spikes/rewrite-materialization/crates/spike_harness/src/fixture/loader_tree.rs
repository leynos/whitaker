//! Capability-confined filesystem reads for [`super::loader`].
//!
//! Every fixture root is opened through a directory capability, and the
//! root's own entry is inspected with `symlink_metadata` before it is opened,
//! so a symlinked `before/` or `after/` directory cannot escape the fixture.
//! A manifest's `sources` key may reuse another fixture's tree, but only when
//! the target is a real fixture directory reached without symbolic links.

use std::io::Read as _;

use camino::{Utf8Component, Utf8Path, Utf8PathBuf};
use cap_std::{ambient_authority, fs_utf8::Dir};
use spike_contract::{WorkspaceRelativePath, model::SourceMap};

use crate::{
    fixture::{
        loader::Side,
        loader_checks::is_safe_identifier,
        manifest::{Manifest, parse_manifest},
    },
    spike_error::HarnessError,
};

/// Open the fixture directory `fixture` under `corpus_root` as a capability.
///
/// The fixture entry is inspected before it is opened, so a symbolic link or
/// a non-directory cannot become the capability root.
///
/// # Errors
///
/// Returns [`HarnessError::Read`] when the corpus or fixture directory cannot
/// be opened, and [`HarnessError::Inconsistent`] when the fixture entry is a
/// symbolic link or not a directory.
pub(super) fn open_fixture(corpus_root: &Utf8Path, fixture: &str) -> Result<Dir, HarnessError> {
    let root = corpus_root.join(fixture);
    let corpus = Dir::open_ambient_dir(corpus_root, ambient_authority())
        .map_err(|error| HarnessError::read(corpus_root, error))?;
    let metadata = corpus
        .symlink_metadata(fixture)
        .map_err(|error| HarnessError::read(&root, error))?;
    if metadata.file_type().is_symlink() {
        return Err(HarnessError::Inconsistent {
            fixture: String::from(root.as_str()),
            detail: format!("`{root}` is a symbolic link, which fixtures refuse"),
        });
    }
    if !metadata.is_dir() {
        return Err(HarnessError::Inconsistent {
            fixture: String::from(root.as_str()),
            detail: format!("`{root}` is not a directory"),
        });
    }
    corpus
        .open_dir(fixture)
        .map_err(|error| HarnessError::read(&root, error))
}

/// Read `manifest_path` through `fixture_dir`, refusing a symbolic manifest.
///
/// # Errors
///
/// Returns [`HarnessError::Read`] when the manifest cannot be read, and
/// [`HarnessError::Inconsistent`] when it is a symbolic link or not UTF-8.
pub(super) fn read_manifest_text(
    fixture_dir: &Dir,
    manifest_path: &Utf8Path,
) -> Result<String, HarnessError> {
    let name = manifest_path.file_name().unwrap_or(manifest_path.as_str());
    let metadata = fixture_dir
        .symlink_metadata(name)
        .map_err(|error| HarnessError::read(manifest_path, error))?;
    if metadata.file_type().is_symlink() {
        return Err(HarnessError::Inconsistent {
            fixture: String::from(manifest_path.as_str()),
            detail: String::from("the manifest is a symbolic link, which fixtures refuse"),
        });
    }
    let mut bytes = Vec::new();
    fixture_dir
        .open(name)
        .and_then(|mut file| file.read_to_end(&mut bytes))
        .map_err(|error| HarnessError::read(manifest_path, error))?;
    String::from_utf8(bytes).map_err(|error| HarnessError::Inconsistent {
        fixture: String::from(manifest_path.as_str()),
        detail: format!("the file is not valid UTF-8: {error}"),
    })
}

/// Read the required `side` tree through `fixture_dir`.
///
/// # Errors
///
/// Returns [`HarnessError::Read`] for an unreadable tree and
/// [`HarnessError::Inconsistent`] when the side root is a symbolic link, not a
/// directory, missing, or holds a symbolic link.
pub(super) fn read_side(
    fixture_dir: &Dir,
    side: Side,
    side_path: &Utf8Path,
) -> Result<SourceMap, HarnessError> {
    let Some(handle) = open_side(fixture_dir, side.directory(), side_path)? else {
        return Err(HarnessError::Inconsistent {
            fixture: String::from(side_path.as_str()),
            detail: format!("the `{}` tree is missing", side.directory()),
        });
    };
    collect_tree(side_path, &handle)
}

/// Read the optional `side` tree through `fixture_dir`.
///
/// # Errors
///
/// Returns [`HarnessError::Read`] for an unreadable tree and
/// [`HarnessError::Inconsistent`] when the side root is a symbolic link, not a
/// directory, or holds a symbolic link.
pub(super) fn read_optional_side(
    fixture_dir: &Dir,
    side: Side,
    side_path: &Utf8Path,
) -> Result<Option<SourceMap>, HarnessError> {
    open_side(fixture_dir, side.directory(), side_path)?
        .map(|handle| collect_tree(side_path, &handle))
        .transpose()
}

/// Open a side directory below `fixture_dir`, refusing symbolic links and
/// returning `None` when the entry does not exist.
fn open_side(
    fixture_dir: &Dir,
    name: &str,
    side_path: &Utf8Path,
) -> Result<Option<Dir>, HarnessError> {
    let metadata = match fixture_dir.symlink_metadata(name) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(HarnessError::read(side_path, error)),
    };
    if metadata.file_type().is_symlink() {
        return Err(HarnessError::Inconsistent {
            fixture: String::from(side_path.as_str()),
            detail: format!("`{side_path}` is a symbolic link, which fixtures refuse"),
        });
    }
    if !metadata.is_dir() {
        return Err(HarnessError::Inconsistent {
            fixture: String::from(side_path.as_str()),
            detail: format!("`{side_path}` is not a directory"),
        });
    }
    fixture_dir
        .open_dir(name)
        .map(Some)
        .map_err(|error| HarnessError::read(side_path, error))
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
    sources: &str,
    requested: &str,
) -> Result<(Dir, Utf8PathBuf), HarnessError> {
    let target = source_target(fixture_root, sources, requested)?;
    let Some(target_name) = target.file_name() else {
        return Err(unauthorized_sources(requested, &target, "it has no name"));
    };
    if !is_safe_identifier(target_name) {
        return Err(unauthorized_sources(
            requested,
            &target,
            "its name is not a safe fixture identifier",
        ));
    }
    let target_dir = Dir::open_ambient_dir(&target, ambient_authority())
        .map_err(|error| HarnessError::read(&target, error))?;
    let manifest_path = target.join("manifest.toml");
    ensure_fixture_manifest(&target_dir, &manifest_path, requested, &target)?;
    let text = read_manifest_text(&target_dir, &manifest_path)?;
    let manifest: Manifest = parse_manifest(&manifest_path, &text)?;
    if manifest.fixture != target_name {
        return Err(unauthorized_sources(
            requested,
            &target,
            "its manifest does not declare that directory's identifier",
        ));
    }
    Ok((target_dir, target.join(Side::Before.directory())))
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

/// Resolve a `sources` value to an authorized fixture directory.
fn source_target(
    fixture_root: &Utf8Path,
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
    let metadata =
        std::fs::symlink_metadata(&target).map_err(|error| HarnessError::read(&target, error))?;
    if !metadata.is_dir() {
        return Err(unauthorized_sources(
            requested,
            &target,
            "it is not a directory",
        ));
    }
    Ok(target)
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
fn unauthorized_sources(requested: &str, target: &Utf8Path, reason: &str) -> HarnessError {
    HarnessError::Inconsistent {
        fixture: String::from(requested),
        detail: format!(
            "`sources` target `{target}` is not an authorized fixture directory: {reason}"
        ),
    }
}

/// Collect the files below an opened side capability into a source map.
fn collect_tree(root: &Utf8Path, handle: &Dir) -> Result<SourceMap, HarnessError> {
    let mut sources = SourceMap::new();
    collect_files(root, handle, "", &mut sources)?;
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
