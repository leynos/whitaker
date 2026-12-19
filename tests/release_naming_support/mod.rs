//! Shared manifest oracle and namespace helpers for release naming tests.
//!
//! The oracle renders the real manifests' binstall templates by literal
//! substitution so a manifest edit and a packager edit cannot drift together.
//! The namespace helpers derive version-free archive prefixes from the real
//! dependency manifest and check the resulting prefix set.

use std::path::{Path, PathBuf};

use toml::Value;
use whitaker_installer::{
    artefact::target::TargetTriple,
    binstall_metadata,
    release_binary::ReleaseBinary,
    release_packaging::archive_filename,
    release_version::ReleaseVersion,
};

/// The manifest each release executable is published from.
pub(crate) fn manifest_for(binary: ReleaseBinary) -> PathBuf {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    match binary {
        ReleaseBinary::Whitaker => root.join("Cargo.toml"),
        ReleaseBinary::WhitakerInstaller => root.join("installer/Cargo.toml"),
    }
}

/// The values binstall substitutes into a template for one release.
#[derive(Clone, Copy)]
pub(crate) struct Substitutions<'a> {
    /// The manifest's `[package].name`.
    pub(crate) name: &'a str,
    /// The manifest's user-facing `[[bin]].name`.
    pub(crate) bin: &'a str,
    /// The release version.
    pub(crate) version: &'a str,
    /// The target triple.
    pub(crate) target: &'a str,
}

/// Render one binstall template by literal substitution, per binstall's rule.
pub(crate) fn render(template: &str, values: Substitutions<'_>) -> String {
    let extension = if values.target == binstall_metadata::WINDOWS_OVERRIDE_TARGET {
        ".exe"
    } else {
        ""
    };
    template
        .replace("{name}", values.name)
        .replace("{bin}", values.bin)
        .replace("{version}", values.version)
        .replace("{target}", values.target)
        .replace("{binary-ext}", extension)
}

/// The manifest facts the oracle renders from.
pub(crate) struct ManifestFacts {
    /// The manifest's `[package].name`.
    pub(crate) package_name: String,
    /// The manifest's user-facing `[[bin]].name`.
    pub(crate) bin_name: String,
    /// The default `pkg-url` template.
    pub(crate) pkg_url: String,
    /// The `bin-dir` template.
    pub(crate) bin_dir: String,
    /// The Windows target's `pkg-url` override.
    pub(crate) windows_pkg_url: String,
}

/// Load the release manifest for `binary`.
fn load_manifest(binary: ReleaseBinary) -> toml::Table {
    let Ok(manifest) = binstall_metadata::load_cargo_toml_from(&manifest_for(binary)) else {
        panic!("the release manifest must parse");
    };
    manifest
}

/// Read the manifest's `[package].name`.
fn package_name(manifest: &toml::Table) -> String {
    let Some(name) = manifest
        .get("package")
        .and_then(Value::as_table)
        .and_then(|package| package.get("name"))
        .and_then(Value::as_str)
    else {
        panic!("the release manifest needs a [package].name");
    };
    name.to_owned()
}

/// Read the manifest's user-facing `[[bin]].name`.
///
/// The user-facing binary is the one `[[bin]]` entry without
/// `required-features`; the installer's helper binaries all carry it.
fn user_bin_name(manifest: &toml::Table) -> String {
    let Some(bins) = manifest.get("bin").and_then(Value::as_array) else {
        panic!("the release manifest needs [[bin]] entries");
    };
    let Some(name) = bins
        .iter()
        .filter(|entry| entry.get("required-features").is_none())
        .find_map(|entry| entry.get("name").and_then(Value::as_str))
    else {
        panic!("the release manifest needs one user-facing binary");
    };
    name.to_owned()
}

/// Read the binstall table's `pkg-url` template.
fn pkg_url_template(table: &toml::Table) -> String {
    let Some(template) = table.get("pkg-url").and_then(Value::as_str) else {
        panic!("the binstall table needs a pkg-url");
    };
    template.to_owned()
}

/// Read the binstall table's `bin-dir` template.
fn bin_dir_template(table: &toml::Table) -> String {
    let Some(template) = table.get("bin-dir").and_then(Value::as_str) else {
        panic!("the binstall table needs a bin-dir");
    };
    template.to_owned()
}

/// Read the Windows override's `pkg-url` template.
fn windows_pkg_url(table: &toml::Table) -> String {
    let Some(url) = table
        .get("overrides")
        .and_then(Value::as_table)
        .and_then(|overrides| overrides.get(binstall_metadata::WINDOWS_OVERRIDE_TARGET))
        .and_then(Value::as_table)
        .and_then(|override_table| override_table.get("pkg-url"))
        .and_then(Value::as_str)
    else {
        panic!("the binstall table needs a Windows pkg-url override");
    };
    url.to_owned()
}

/// Read the package name, user binary name, and templates from a manifest.
///
/// Every read panics with `let-else` rather than `expect`, so Clippy's
/// `expect_used` and `no_expect_outside_tests` stay clean outside tests.
pub(crate) fn manifest_facts(binary: ReleaseBinary) -> ManifestFacts {
    let manifest = load_manifest(binary);
    let Ok(table) = binstall_metadata::extract_binstall_table(&manifest) else {
        panic!("the release manifest needs a binstall table");
    };
    ManifestFacts {
        package_name: package_name(&manifest),
        bin_name: user_bin_name(&manifest),
        pkg_url: pkg_url_template(&table),
        bin_dir: bin_dir_template(&table),
        windows_pkg_url: windows_pkg_url(&table),
    }
}

/// The `pkg-url` template a manifest uses for `target`.
pub(crate) fn pkg_url_for<'a>(facts: &'a ManifestFacts, target: &TargetTriple) -> &'a str {
    if target.as_str() == binstall_metadata::WINDOWS_OVERRIDE_TARGET {
        &facts.windows_pkg_url
    } else {
        &facts.pkg_url
    }
}

/// The last path segment of a URL.
pub(crate) fn last_segment(url: &str) -> &str { url.rsplit('/').next().unwrap_or(url) }

/// The ten `(binary, target)` pairs the release builds.
pub(crate) fn pairs() -> impl Iterator<Item = (ReleaseBinary, TargetTriple)> {
    ReleaseBinary::ALL.into_iter().flat_map(|binary| {
        TargetTriple::supported().iter().map(move |target| {
            let Ok(triple) = TargetTriple::try_from(*target) else {
                panic!("TargetTriple::supported() named an inadmissible target: {target}");
            };
            (binary, triple)
        })
    })
}

/// Return the version-free prefix of a release archive name.
pub(crate) fn version_free_prefix(binary: ReleaseBinary, target: &TargetTriple) -> String {
    let Ok(version) = ReleaseVersion::try_from("0.4.0") else {
        panic!("0.4.0 must be an admissible release version");
    };
    let name = archive_filename(binary, &version, target);
    let extension = if target.is_windows() { "zip" } else { "tgz" };
    let suffix = format!("v0.4.0.{extension}");
    let Some(prefix) = name.strip_suffix(&suffix) else {
        panic!("{name} must end with {suffix}");
    };
    prefix.to_owned()
}

/// Return every dependency binary's version-free prefix for every target.
///
/// The entries come from the real embedded manifest, so a dependency rename,
/// addition, or version change is checked without editing this oracle.
pub(crate) fn dependency_prefixes() -> Vec<String> {
    let Ok(dependencies) = whitaker_installer::dependency_binaries::parse_manifest(
        whitaker_installer::dependency_binaries::manifest_contents(),
    ) else {
        panic!("the embedded dependency manifest must parse");
    };
    let mut prefixes = Vec::new();
    for dependency in dependencies {
        for target in TargetTriple::supported() {
            let Ok(triple) = TargetTriple::try_from(*target) else {
                panic!("TargetTriple::supported() named an inadmissible target: {target}");
            };
            let name =
                whitaker_installer::dependency_binaries::archive_filename(&dependency, &triple);
            let extension = if triple.is_windows() { "zip" } else { "tgz" };
            let suffix = format!("v{}.{extension}", dependency.version());
            let Some(prefix) = name.strip_suffix(&suffix) else {
                panic!("dependency archive {name} must end with {suffix}");
            };
            prefixes.push(prefix.to_owned());
        }
    }
    prefixes
}

/// Report whether no element of `prefixes` is a prefix of another.
pub(crate) fn is_prefix_free(prefixes: &[String]) -> bool {
    prefixes.iter().enumerate().all(|(index, left)| {
        prefixes
            .iter()
            .enumerate()
            .filter(|(other_index, _)| *other_index != index)
            .all(|(_, right)| !right.starts_with(left.as_str()))
    })
}

/// Assert no element of `prefixes` is a prefix of another, and all differ.
pub(crate) fn assert_prefix_free(prefixes: &[String]) {
    for (index, left) in prefixes.iter().enumerate() {
        for (other_index, right) in prefixes.iter().enumerate() {
            if index == other_index {
                continue;
            }
            assert!(
                !right.starts_with(left.as_str()),
                "{left:?} is a prefix of {right:?}, so their assets could collide"
            );
        }
    }
}
