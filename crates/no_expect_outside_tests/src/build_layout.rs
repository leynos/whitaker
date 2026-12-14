//! Locates the per-package output directories of Cargo's build-dir layout.
//!
//! Cargo's build-dir layout keeps each dependency's artefacts in its own
//! `build/<package>/<hash>/out` directory, so the UI-test harness must search
//! every one of them for dependency rlibs. All reads go through a capability
//! root, as the rest of the test targets do.

use std::path::{Path, PathBuf};

use whitaker_common::test_support::fixture_fs::open_root;

/// Lists the sibling `build/<package>/<hash>/out` directories when `deps_dir`
/// is itself one (Cargo's build-dir layout); empty for the classic `deps`
/// layout, where every artefact already sits in `deps_dir`.
pub(crate) fn layout_out_directories(deps_dir: &Path) -> Vec<PathBuf> {
    let Some(build_dir) = deps_dir
        .ancestors()
        .nth(3)
        .filter(|build| build.file_name().is_some_and(|name| name == "build"))
    else {
        return Vec::new();
    };
    subdirectories(build_dir)
        .iter()
        .flat_map(|package| subdirectories(package))
        .map(|hash| hash.join("out"))
        .filter(|out| out != deps_dir && open_root(out).is_ok())
        .collect()
}

/// The `-L dependency=` flags that make rustc search every per-package output
/// directory of the build-dir layout.
pub(crate) fn layout_search_flags(deps_dir: &Path) -> Vec<String> {
    layout_out_directories(deps_dir)
        .into_iter()
        .flat_map(|directory| {
            [
                "-L".to_owned(),
                format!("dependency={}", directory.display()),
            ]
        })
        .collect()
}

/// Lists the immediate subdirectories of `directory`; unreadable directories
/// contribute nothing.
fn subdirectories(directory: &Path) -> Vec<PathBuf> {
    let Ok(root) = open_root(directory) else {
        return Vec::new();
    };
    let Ok(entries) = root.entries() else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .map(|entry| directory.join(entry.file_name()))
        .collect()
}
