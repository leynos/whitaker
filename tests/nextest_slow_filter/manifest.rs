//! Read the explicit `[[test]]` targets a package manifest declares.
//!
//! Explicit manifest entries are the one way a test target can appear without
//! matching the `tests` directory layout: a `[[test]]` table names any path.
//! Discovery therefore treats an explicit entry as a bypass to report rather
//! than as another target to classify; the repository relies on auto-discovery,
//! and a new entry is a review event.

use cap_std::fs_utf8::Dir;

/// Return the names of the `[[test]]` targets `package_root/Cargo.toml` declares.
///
/// An empty list is the expected state: the installer relies on auto-discovery,
/// so an explicit entry is a new bypass to review. The names are returned
/// sorted so the failure message is stable.
pub(crate) fn declared_test_targets(root: &Dir, package_root: &str) -> Result<Vec<String>, String> {
    let manifest_path = format!("{package_root}/Cargo.toml");
    let text = root
        .read_to_string(&manifest_path)
        .map_err(|error| format!("cannot read {manifest_path}: {error}"))?;
    let manifest: toml::Value = toml::from_str(&text)
        .map_err(|error| format!("{manifest_path} is not valid TOML: {error}"))?;

    Ok(declared_test_targets_from(&manifest))
}

/// Return the names an already-parsed manifest declares, sorted.
///
/// Split from the reader so a regression case can pose an explicit entry
/// without a manifest file, and so the check that reports the entry is a pure
/// function of the parsed data.
pub(crate) fn declared_test_targets_from(manifest: &toml::Value) -> Vec<String> {
    let Some(entries) = manifest.get("test").and_then(toml::Value::as_array) else {
        return Vec::new();
    };

    let mut names: Vec<String> = entries
        .iter()
        .enumerate()
        .map(|(index, entry)| {
            entry
                .get("name")
                .and_then(toml::Value::as_str)
                .map_or_else(|| format!("<entry {index} with no name>"), str::to_owned)
        })
        .collect();
    names.sort();
    names
}
