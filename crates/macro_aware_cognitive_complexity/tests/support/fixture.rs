//! The fixture configuration and the paths that locate a fixture project.

use camino::Utf8PathBuf;
use tempfile::TempDir;

// The fixture configuration reports every function that scores at all.
pub(crate) const FIXTURE_DYLINT_CONFIG: &str = include_str!("../data/fixture_dylint.toml");

/// Return a UTF-8 view of a temporary directory's path.
pub(crate) fn utf8_temp_path(directory: &TempDir) -> anyhow::Result<Utf8PathBuf> {
    Utf8PathBuf::from_path_buf(directory.path().to_path_buf())
        .map_err(|path| anyhow::anyhow!("temporary path is not UTF-8: {}", path.display()))
}
