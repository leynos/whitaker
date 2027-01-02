//! Per-invocation temporary directories for compiler work.
//!
//! Every CLI invocation owns a fresh directory under
//! `<target-dir>/runs/invocation-*`, so two concurrent `compare` or `fixtures`
//! runs cannot delete or rewrite each other's packages, target directories, or
//! outcome files. The directory is removed when the invocation ends; a cleanup
//! failure is ignored rather than reported as an error, as EP-M3 requires.

use camino::{Utf8Path, Utf8PathBuf};

use crate::spike_error::HarnessError;

/// A temporary directory owned by one `rewrite-spike` invocation.
pub struct Invocation {
    /// Kept alive for the invocation's lifetime; removal happens on drop.
    _directory: tempfile::TempDir,
    root: Utf8PathBuf,
}

impl Invocation {
    /// Create a fresh invocation directory under `<target_dir>/runs`.
    ///
    /// # Errors
    ///
    /// Returns [`HarnessError::Write`] when the runs directory cannot be
    /// created or is not representable as UTF-8.
    pub fn under(target_dir: &Utf8Path) -> Result<Self, HarnessError> {
        let runs = target_dir.join("runs");
        std::fs::create_dir_all(&runs).map_err(|error| HarnessError::write(&runs, error))?;
        let directory = tempfile::Builder::new()
            .prefix("invocation-")
            .tempdir_in(&runs)
            .map_err(|error| HarnessError::write(&runs, error))?;
        let root = Utf8PathBuf::from_path_buf(directory.path().to_path_buf()).map_err(|raw| {
            HarnessError::Write {
                path: runs.clone(),
                source: std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    format!("the invocation path `{}` is not UTF-8", raw.display()),
                ),
            }
        })?;
        Ok(Self {
            _directory: directory,
            root,
        })
    }

    /// Return the invocation's root directory.
    #[must_use]
    pub fn root(&self) -> &Utf8Path { &self.root }

    /// Return the directory probe and fixture packages are written under.
    #[must_use]
    pub fn packages(&self) -> Utf8PathBuf { self.root.join("packages") }

    /// Return the directory backend outcome files are written under.
    #[must_use]
    pub fn outcomes(&self) -> Utf8PathBuf { self.root.join("outcomes") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_invocations_own_disjoint_directories() {
        let directory = tempfile::tempdir().expect("a temporary target must be creatable");
        let target = Utf8PathBuf::from_path_buf(directory.path().to_path_buf())
            .expect("the temporary path must be UTF-8");
        let first = Invocation::under(&target).expect("the first invocation must be created");
        let second = Invocation::under(&target).expect("the second invocation must be created");
        assert_ne!(
            first.root(),
            second.root(),
            "concurrent invocations must not share a root"
        );
        assert_ne!(
            first.packages(),
            second.packages(),
            "concurrent invocations must not share packages"
        );
        assert_ne!(
            first.outcomes(),
            second.outcomes(),
            "concurrent invocations must not share outcomes"
        );
        let marker = first.packages().join("marker.txt");
        std::fs::create_dir_all(first.packages())
            .expect("the packages directory must be creatable");
        std::fs::write(&marker, "first").expect("the marker must be writable");
        drop(second);
        assert!(
            marker.exists(),
            "dropping another invocation must not remove the first's files"
        );
    }
}
