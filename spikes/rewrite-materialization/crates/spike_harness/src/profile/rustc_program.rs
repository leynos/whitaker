//! Resolving the compiler program shared by the identity query and builds.
//!
//! The identity query and nested Cargo runs must name the same compiler. A
//! rustup Cargo proxy prepends `CARGO_HOME/bin` to `PATH`, so passing a bare
//! `rustc` to Cargo can select a different binary from the one the query ran.
//! Resolving the inherited `PATH` once, against the process working directory,
//! yields an absolute program that both the query and `CARGO_BUILD_RUSTC` name
//! verbatim, so the proxy's `PATH` rewrite cannot move either of them.

use std::{ffi::OsStr, io, path::Path};

use camino::{Utf8Path, Utf8PathBuf};

use crate::spike_error::HarnessError;

/// Resolve the `rustc` executable found on `search_path`.
///
/// The composition root supplies the inherited `PATH` value and the process
/// working directory; this module never reads the process environment. Empty
/// and relative `PATH` entries are resolved against `working_directory`, so
/// the returned path never depends on the search path a later process (such
/// as a Cargo proxy that prepends `CARGO_HOME/bin`) sees.
///
/// # Errors
///
/// Returns [`HarnessError::CompilerResolution`] when `search_path` is absent,
/// when a candidate's metadata cannot be inspected, when no candidate is an
/// absolute UTF-8 executable, or when the resolved executable's path is not
/// UTF-8. The caller fails closed instead of passing a bare program name to
/// both the query and the builds.
pub fn resolve_rustc(
    search_path: Option<&OsStr>,
    working_directory: &Utf8Path,
) -> Result<Utf8PathBuf, HarnessError> {
    let Some(inherited_path) = search_path else {
        return Err(HarnessError::CompilerResolution {
            message: String::from("the search path is unset"),
        });
    };
    let name = format!("rustc{}", std::env::consts::EXE_SUFFIX);
    for directory in std::env::split_paths(inherited_path) {
        let base = if directory.as_os_str().is_empty() {
            working_directory.as_std_path().to_path_buf()
        } else if directory.is_absolute() {
            directory
        } else {
            working_directory.as_std_path().join(directory)
        };
        let candidate = base.join(&name);
        if !candidate.is_absolute() || !is_executable(&candidate)? {
            continue;
        }
        return Utf8PathBuf::from_path_buf(candidate).map_err(|raw| {
            HarnessError::CompilerResolution {
                message: format!("the resolved compiler `{}` is not UTF-8", raw.display()),
            }
        });
    }
    Err(HarnessError::CompilerResolution {
        message: format!("no executable `{name}` was found on the search path"),
    })
}

/// Return whether `path` is an executable file.
///
/// A missing candidate (`NotFound`) is a normal search-path miss and returns
/// `false`. Any other metadata error is returned, because treating an
/// unreadable candidate as absent would hide a permissions or I/O fault
/// behind a later candidate or a bare-name fallback.
///
/// # Errors
///
/// Returns [`HarnessError::CompilerResolution`] when the candidate's metadata
/// cannot be read for a reason other than absence.
fn is_executable(path: &Path) -> Result<bool, HarnessError> {
    match std::fs::metadata(path) {
        Ok(metadata) => Ok(is_executable_file(&metadata)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(HarnessError::CompilerResolution {
            message: format!("cannot inspect `{}`: {error}", path.display()),
        }),
    }
}

/// Return whether `metadata` describes an executable file.
#[cfg(unix)]
fn is_executable_file(metadata: &std::fs::Metadata) -> bool {
    use std::os::unix::fs::PermissionsExt;
    metadata.is_file() && metadata.permissions().mode() & 0o111 != 0
}

/// Return whether `metadata` describes an executable file.
#[cfg(not(unix))]
fn is_executable_file(metadata: &std::fs::Metadata) -> bool { metadata.is_file() }

#[cfg(test)]
mod tests {
    use std::ffi::OsString;

    use rstest::rstest;

    use super::*;

    /// Write an executable script at `path`.
    #[cfg(unix)]
    fn script(path: &Path) -> std::io::Result<()> {
        use std::os::unix::fs::PermissionsExt;
        let Some(parent) = path.parent() else {
            return Err(std::io::Error::other("the script needs a parent"));
        };
        std::fs::create_dir_all(parent)?;
        std::fs::write(path, "#!/bin/sh\nexit 0\n")?;
        let mut permissions = std::fs::metadata(path)?.permissions();
        permissions.set_mode(0o755);
        std::fs::set_permissions(path, permissions)
    }

    /// Join `directories` into a `PATH`-shaped value.
    fn search_path(directories: &[&Path]) -> Result<OsString, std::env::JoinPathsError> {
        let entries: Vec<std::path::PathBuf> =
            directories.iter().map(|path| path.to_path_buf()).collect();
        std::env::join_paths(entries)
    }

    /// Return the temporary directory as a UTF-8 working directory.
    fn working_directory(directory: &tempfile::TempDir) -> Utf8PathBuf {
        Utf8PathBuf::from_path_buf(directory.path().to_path_buf())
            .expect("the temporary path must be UTF-8")
    }

    /// What a search path holds before its `rustc` entries.
    #[cfg(unix)]
    #[derive(Clone, Copy)]
    enum SearchShape {
        /// An executable script in the first directory.
        ExecutableFirst,
        /// A non-executable first entry skipped for an executable second one.
        NonExecutableFirst,
        /// An empty first component, meaning the working directory.
        EmptyFirstComponent,
        /// A relative first component, resolved against the working directory.
        RelativeFirstComponent,
    }

    #[cfg(unix)]
    #[rstest]
    #[case::executable_first(SearchShape::ExecutableFirst)]
    #[case::non_executable_first(SearchShape::NonExecutableFirst)]
    #[case::empty_first_component(SearchShape::EmptyFirstComponent)]
    #[case::relative_first_component(SearchShape::RelativeFirstComponent)]
    fn the_search_path_resolves_to_the_winning_absolute_rustc(#[case] shape: SearchShape) {
        let directory = tempfile::tempdir().expect("a temporary directory must be creatable");
        let workdir = working_directory(&directory);
        let first = workdir.join("first");
        let second = workdir.join("second");
        let relative = workdir.join("toolbin");
        for path in [&first, &second, &relative] {
            std::fs::create_dir_all(path).expect("a search directory must be creatable");
        }
        let (first_entry, winning): (std::path::PathBuf, Utf8PathBuf) = match shape {
            SearchShape::ExecutableFirst => {
                script(first.join("rustc").as_std_path())
                    .expect("the first script must be writable");
                script(second.join("rustc").as_std_path())
                    .expect("the second script must be writable");
                (first.as_std_path().to_path_buf(), first.join("rustc"))
            }
            SearchShape::NonExecutableFirst => {
                std::fs::write(first.join("rustc"), "not executable")
                    .expect("the file must be writable");
                script(second.join("rustc").as_std_path())
                    .expect("the second script must be writable");
                (first.as_std_path().to_path_buf(), second.join("rustc"))
            }
            SearchShape::EmptyFirstComponent => {
                script(workdir.join("rustc").as_std_path())
                    .expect("the working-directory script must be writable");
                script(second.join("rustc").as_std_path())
                    .expect("the second script must be writable");
                (std::path::PathBuf::from(""), workdir.join("rustc"))
            }
            SearchShape::RelativeFirstComponent => {
                script(relative.join("rustc").as_std_path())
                    .expect("the relative script must be writable");
                script(second.join("rustc").as_std_path())
                    .expect("the second script must be writable");
                (std::path::PathBuf::from("toolbin"), relative.join("rustc"))
            }
        };
        let path =
            search_path(&[&first_entry, second.as_std_path()]).expect("the search path must join");
        let resolved = resolve_rustc(Some(&path), &workdir)
            .expect("the winning search-path entry must resolve to an absolute rustc");
        assert!(
            resolved.is_absolute(),
            "the resolved compiler must be absolute, got {resolved}"
        );
        assert_eq!(
            resolved, winning,
            "only the winning entry's absolute rustc may be resolved"
        );
    }

    /// Whether `result` is a closed compiler-resolution failure.
    fn is_resolution_failure<T>(result: &Result<T, HarnessError>) -> bool {
        matches!(result, Err(HarnessError::CompilerResolution { .. }))
    }

    /// The shape of a search path that must fail closed.
    #[derive(Clone, Copy)]
    enum FailureCase {
        /// A search path with no `rustc` entry.
        NoRustc,
        /// No search path at all.
        UnsetPath,
    }

    #[rstest]
    #[case::no_rustc(FailureCase::NoRustc)]
    #[case::unset_path(FailureCase::UnsetPath)]
    fn a_search_path_without_a_usable_rustc_fails_closed(#[case] case: FailureCase) {
        let directory = tempfile::tempdir().expect("a temporary directory must be creatable");
        let workdir = working_directory(&directory);
        let (described, path) = match case {
            FailureCase::NoRustc => (
                "a search path without rustc",
                Some(search_path(&[workdir.as_std_path()]).expect("the search path must join")),
            ),
            FailureCase::UnsetPath => ("an absent search path", None),
        };
        assert!(
            is_resolution_failure(&resolve_rustc(path.as_deref(), &workdir)),
            "{described} must fail closed rather than name a bare rustc"
        );
    }

    #[cfg(unix)]
    #[test]
    fn an_unreadable_candidate_surfaces_the_metadata_failure() {
        // A regular file where a PATH directory is expected makes `metadata`
        // fail with `NotADirectory`, which is not a `NotFound` miss. The
        // resolver must report it rather than skip the entry and accept a
        // later compiler.
        let directory = tempfile::tempdir().expect("a temporary directory must be creatable");
        let workdir = working_directory(&directory);
        let not_a_directory = workdir.join("not-a-directory");
        std::fs::write(&not_a_directory, "plain file").expect("the file must be writable");
        let later = workdir.join("later");
        script(later.join("rustc").as_std_path()).expect("the later script must be writable");
        let path = search_path(&[not_a_directory.as_std_path(), later.as_std_path()])
            .expect("the search path must join");
        let result = resolve_rustc(Some(&path), &workdir);
        assert!(
            is_resolution_failure(&result),
            "an unreadable candidate must surface its metadata failure, got {result:?}"
        );
    }
}
