//! Ambient summary-file access for the UI harness.
//!
//! The child process writes the summary to a path under the system temporary
//! directory, which the harness shares by absolute path. That path has no
//! parent capability to scope to, so this module is exempted in `dylint.toml`
//! rather than migrated to `cap_std`.

use std::path::Path;

/// Reads the summary the child process wrote, then removes it.
pub(crate) fn take_summary(path: &Path) -> String {
    let summary = match std::fs::read_to_string(path) {
        Ok(summary) => summary,
        Err(error) => panic!("statement I/O summary should be written: {error}"),
    };
    let _cleanup_result = std::fs::remove_file(path);
    summary
}
