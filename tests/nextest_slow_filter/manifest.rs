//! Read the explicit `[[test]]` targets a package manifest declares.
//!
//! Explicit manifest entries are the one way a test target can appear without
//! matching the `tests` directory layout: a `[[test]]` table names any path.
//! Discovery therefore treats an explicit entry as a bypass to report rather
//! than as another target to classify; the repository relies on auto-discovery,
//! and a new entry is a review event.

use cap_std::fs_utf8::Dir;

/// Return the package name an already-parsed manifest declares.
pub(crate) fn package_name(manifest: &toml::Value) -> Option<String> {
    manifest
        .get("package")
        .and_then(|package| package.get("name"))
        .and_then(toml::Value::as_str)
        .map(str::to_owned)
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

/// Return whether the manifest disables test auto-discovery.
///
/// `[package] autotests = false` turns off the `tests` directory scan, so the
/// explicit `[[test]]` reader and the discovered inventory would both be
/// incomplete while every check still passed. Cargo treats the flag as
/// `Some(false)` meaning disabled and anything else as enabled; the returned
/// `true` here means "auto-discovery is disabled", which the guard treats as a
/// bypass to report.
pub(crate) fn disables_test_auto_discovery(manifest: &toml::Value) -> bool {
    manifest
        .get("package")
        .and_then(|package| package.get("autotests"))
        .and_then(toml::Value::as_bool)
        == Some(false)
}

/// Read `package_root/Cargo.toml` and return its parsed manifest.
pub(crate) fn read_manifest(root: &Dir, package_root: &str) -> Result<toml::Value, String> {
    let manifest_path = format!("{package_root}/Cargo.toml");
    let text = root
        .read_to_string(&manifest_path)
        .map_err(|error| format!("cannot read {manifest_path}: {error}"))?;
    toml::from_str(&text).map_err(|error| format!("{manifest_path} is not valid TOML: {error}"))
}
