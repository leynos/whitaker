//! Capability-confined filesystem reads for [`super::loader`].
//!
//! Every fixture root is opened through a directory capability, and the
//! root's own entry is inspected with `symlink_metadata` before it is opened,
//! so a symlinked `before/` or `after/` directory cannot escape the fixture.
//! A manifest's `sources` key may reuse another fixture's tree, but only when
//! the target is an authorized fixture directory reached without symbolic
//! links; `loader_checks::authorized_source_target` decides that policy.

use std::io::Read as _;

use camino::Utf8Path;
use cap_std::{ambient_authority, fs_utf8::Dir};
use spike_contract::{WorkspaceRelativePath, model::SourceMap};

use crate::{fixture::loader::Side, spike_error::HarnessError};

/// Open the corpus root and capture its identity from the capability.
///
/// The capability is retained across fixture loading and `sources`
/// resolution, so every requesting fixture and every `sources` target are
/// opened relative to the one corpus directory selected at the start of the
/// load. Replacing the corpus path afterwards cannot change which directory
/// is read.
///
/// # Errors
///
/// Returns [`HarnessError::Read`] when the corpus root cannot be opened.
pub(super) fn open_corpus(corpus_root: &Utf8Path) -> Result<VerifiedRoot, HarnessError> {
    let dir = Dir::open_ambient_dir(corpus_root, ambient_authority())
        .map_err(|error| HarnessError::read(corpus_root, error))?;
    let metadata = dir
        .dir_metadata()
        .map_err(|error| HarnessError::read(corpus_root, error))?;
    Ok(VerifiedRoot {
        dir,
        identity: RootIdentity::of_cap(&metadata),
    })
}

/// Open the fixture directory `fixture` under the retained corpus `corpus`.
///
/// The fixture entry is inspected before it is opened, so a symbolic link or
/// a non-directory cannot become the capability root.
///
/// # Errors
///
/// Returns [`HarnessError::Read`] when the fixture directory cannot be
/// opened, and [`HarnessError::Inconsistent`] when the fixture entry is a
/// symbolic link or not a directory.
pub(super) fn open_fixture(
    corpus: &Dir,
    corpus_root: &Utf8Path,
    fixture: &str,
) -> Result<Dir, HarnessError> {
    let root = corpus_root.join(fixture);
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

/// Inspect, open and authorize an authorized fixture root candidate.
///
/// The root entry is inspected without following links and opened as a
/// capability. The identity is then captured from the opened directory and
/// the path is re-inspected and required to match it, so a swap before the
/// open redirects authorization to the opened directory rather than to a
/// path that changed later. The returned identity is retained with the open
/// capability, whose open file description keeps the directory's identity
/// from being reused while it is held.
///
/// # Errors
///
/// Returns [`HarnessError::Read`] when the root cannot be inspected or
/// opened, and [`HarnessError::Inconsistent`] when it is a symbolic link, not
/// a directory, or changed while it was being opened.
pub(super) fn open_authorized_root(candidate: &Utf8Path) -> Result<VerifiedRoot, HarnessError> {
    let inspected = std::fs::symlink_metadata(candidate)
        .map_err(|error| HarnessError::read(candidate, error))?;
    if !inspected.is_dir() {
        return Err(HarnessError::Inconsistent {
            fixture: String::from(candidate.as_str()),
            detail: format!("`{candidate}` is not a directory"),
        });
    }
    let root_dir = Dir::open_ambient_dir(candidate, ambient_authority())
        .map_err(|error| HarnessError::read(candidate, error))?;
    let opened = root_dir
        .dir_metadata()
        .map_err(|error| HarnessError::read(candidate, error))?;
    if !opened.is_dir() {
        return Err(HarnessError::Inconsistent {
            fixture: String::from(candidate.as_str()),
            detail: format!("`{candidate}` is not a directory"),
        });
    }
    let identity = RootIdentity::of_cap(&opened);
    verify_root_identity(&root_dir, candidate, &identity)?;
    Ok(VerifiedRoot {
        dir: root_dir,
        identity,
    })
}

/// An opened fixture root together with the identity captured from its capability.
///
/// Retaining the capability and its identity together lets the loader retain
/// the requesting corpus root across `sources` resolution and compare the
/// reopened root against the one selected at the start of the load.
pub(super) struct VerifiedRoot {
    /// The opened directory capability.
    pub(super) dir: Dir,
    /// The identity captured from that opened directory.
    pub(super) identity: RootIdentity,
}

/// The identity of an authorized fixture root captured from its capability.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct RootIdentity {
    /// Device and inode on Unix; zero on other platforms.
    dev: u64,
    ino: u64,
    #[cfg(not(unix))]
    _private: (),
}

impl RootIdentity {
    /// Capture the identity from an opened directory's metadata.
    #[cfg(unix)]
    fn of_cap(metadata: &cap_std::fs::Metadata) -> Self {
        use cap_std::fs::MetadataExt as _;
        Self {
            dev: metadata.dev(),
            ino: metadata.ino(),
        }
    }

    /// Capture the identity from an opened directory's metadata.
    #[cfg(not(unix))]
    fn of_cap(_metadata: &cap_std::fs::Metadata) -> Self {
        Self {
            dev: 0,
            ino: 0,
            _private: (),
        }
    }

    /// Return whether `metadata` describes this identity.
    #[cfg(unix)]
    fn matches_cap(&self, metadata: &cap_std::fs::Metadata) -> bool {
        use cap_std::fs::MetadataExt as _;
        metadata.is_dir() && metadata.dev() == self.dev && metadata.ino() == self.ino
    }

    /// Return whether `metadata` describes this identity.
    #[cfg(not(unix))]
    fn matches_cap(&self, metadata: &cap_std::fs::Metadata) -> bool { metadata.is_dir() }

    /// Return whether `metadata` describes this identity.
    #[cfg(unix)]
    pub(super) fn matches_std_metadata(&self, metadata: &std::fs::Metadata) -> bool {
        use std::os::unix::fs::MetadataExt as _;
        metadata.is_dir() && metadata.dev() == self.dev && metadata.ino() == self.ino
    }

    /// Return whether `metadata` describes this identity.
    #[cfg(not(unix))]
    pub(super) fn matches_std_metadata(&self, metadata: &std::fs::Metadata) -> bool {
        metadata.is_dir()
    }
}

/// Verify that the opened root and the path after the open match `identity`.
pub(super) fn verify_root_identity(
    root_dir: &Dir,
    root: &Utf8Path,
    identity: &RootIdentity,
) -> Result<(), HarnessError> {
    let opened = root_dir
        .dir_metadata()
        .map_err(|error| HarnessError::read(root, error))?;
    let current =
        std::fs::symlink_metadata(root).map_err(|error| HarnessError::read(root, error))?;
    if !identity.matches_cap(&opened) || !identity.matches_std_metadata(&current) {
        return Err(HarnessError::Inconsistent {
            fixture: String::from(root.as_str()),
            detail: format!("`{root}` changed after it was authorized"),
        });
    }
    Ok(())
}

/// Return whether `before` and `after` describe the same directory.
#[cfg(unix)]
pub(super) fn same_directory(
    before: &cap_std::fs::Metadata,
    after: &cap_std::fs::Metadata,
) -> bool {
    use cap_std::fs::MetadataExt as _;
    after.is_dir() && before.dev() == after.dev() && before.ino() == after.ino()
}

/// Return whether `before` and `after` describe the same directory.
#[cfg(not(unix))]
fn same_directory(before: &cap_std::fs::Metadata, after: &cap_std::fs::Metadata) -> bool {
    before.is_dir() && after.is_dir()
}
