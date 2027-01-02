//! Resolving the compiler program shared by the identity query and builds.
//!
//! The identity query and nested Cargo runs must name the same compiler. A
//! rustup Cargo proxy prepends `CARGO_HOME/bin` to `PATH`, so passing a bare
//! `rustc` to Cargo can select a different binary from the one the query ran.
//! Resolving the inherited `PATH` once and passing that same path to both
//! binds them together regardless of what the proxy does to `PATH`.

use std::{ffi::OsStr, path::Path};

use camino::Utf8PathBuf;

/// Resolve the `rustc` executable found on `search_path`.
///
/// The composition root supplies the inherited `PATH` value; this module never
/// reads the process environment. The first executable entry is returned as a
/// path, so both the identity query and `CARGO_BUILD_RUSTC` name it verbatim.
/// When no entry holds an executable, the bare `rustc` name is returned and
/// the operating system resolves it through the process search path.
#[must_use]
pub fn resolve_rustc(search_path: Option<&OsStr>) -> Utf8PathBuf {
    let Some(inherited_path) = search_path else {
        return default_rustc();
    };
    let name = format!("rustc{}", std::env::consts::EXE_SUFFIX);
    for directory in std::env::split_paths(inherited_path) {
        let candidate = directory.join(&name);
        if is_executable(&candidate)
            && let Ok(path) = Utf8PathBuf::from_path_buf(candidate)
        {
            return path;
        }
    }
    default_rustc()
}

/// Return the bare compiler name used when no executable is found.
fn default_rustc() -> Utf8PathBuf { Utf8PathBuf::from("rustc") }

/// Return whether `path` is an executable file.
#[cfg(unix)]
fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path)
        .is_ok_and(|metadata| metadata.is_file() && metadata.permissions().mode() & 0o111 != 0)
}

/// Return whether `path` is an executable file.
#[cfg(not(unix))]
fn is_executable(path: &Path) -> bool { path.is_file() }

#[cfg(all(test, unix))]
mod tests {
    use std::{os::unix::fs::PermissionsExt, path::PathBuf};

    use rstest::rstest;

    use super::*;

    /// Write an executable script at `path`.
    fn script(path: &Path) -> std::io::Result<()> {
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
    fn search_path(directories: &[&Path]) -> Result<std::ffi::OsString, std::env::JoinPathsError> {
        let entries: Vec<PathBuf> = directories.iter().map(|path| path.to_path_buf()).collect();
        std::env::join_paths(entries)
    }

    /// Whether the first search-path entry holds an executable `rustc`.
    #[derive(Clone, Copy)]
    enum FirstEntry {
        /// An executable script that must win.
        Executable,
        /// A non-executable file that must be skipped.
        NonExecutable,
    }

    #[rstest]
    #[case::executable_wins(FirstEntry::Executable)]
    #[case::non_executable_is_skipped(FirstEntry::NonExecutable)]
    fn the_first_executable_rustc_on_the_search_path_is_resolved(#[case] first: FirstEntry) {
        let directory = tempfile::tempdir().expect("a temporary directory must be creatable");
        let first_dir = directory.path().join("first");
        let second_dir = directory.path().join("second");
        std::fs::create_dir_all(&first_dir).expect("the first directory must be creatable");
        match first {
            FirstEntry::Executable => {
                script(&first_dir.join("rustc")).expect("the first script must be writable");
            }
            FirstEntry::NonExecutable => {
                std::fs::write(first_dir.join("rustc"), "not executable")
                    .expect("the file must be writable");
            }
        }
        script(&second_dir.join("rustc")).expect("the second script must be writable");
        let path = search_path(&[&first_dir, &second_dir]).expect("the search path must join");
        let winning = match first {
            FirstEntry::Executable => &first_dir,
            FirstEntry::NonExecutable => &second_dir,
        };
        let expected =
            Utf8PathBuf::from_path_buf(winning.join("rustc")).expect("the path must be UTF-8");
        assert_eq!(
            resolve_rustc(Some(&path)),
            expected,
            "only the first executable rustc on the search path may be resolved"
        );
    }

    #[test]
    fn a_search_path_without_rustc_falls_back_to_the_bare_name() {
        let directory = tempfile::tempdir().expect("a temporary directory must be creatable");
        let path = search_path(&[directory.path()]).expect("the search path must join");
        assert_eq!(
            resolve_rustc(Some(&path)),
            Utf8PathBuf::from("rustc"),
            "a search path without rustc must fall back to the bare name"
        );
    }

    #[test]
    fn no_search_path_falls_back_to_the_bare_name() {
        assert_eq!(
            resolve_rustc(None),
            Utf8PathBuf::from("rustc"),
            "an absent search path must fall back to the bare name"
        );
    }
}
