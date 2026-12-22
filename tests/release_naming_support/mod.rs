//! Shared manifest oracle and namespace helpers for release naming tests.
//!
//! The oracle renders the real manifests' binstall templates by literal
//! substitution, so a manifest and the packager cannot disagree unnoticed. It
//! cannot detect the same wrong name in both; fixed-name tests cover that.
//! The namespace helpers derive version-free archive prefixes from the real
//! dependency manifest and check the resulting prefix set.

use std::collections::BTreeMap;

use camino::{Utf8Path, Utf8PathBuf};
use toml::Value;
use whitaker_installer::{
    artefact::target::TargetTriple,
    binstall_metadata,
    release_binary::ReleaseBinary,
    release_packaging::archive_filename,
    release_version::ReleaseVersion,
};

/// Locate the manifest each release executable is published from.
pub(crate) fn manifest_for(binary: ReleaseBinary) -> Utf8PathBuf {
    let root = Utf8Path::new(env!("CARGO_MANIFEST_DIR"));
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

/// Templates overridden for one target in the binstall table.
#[derive(Default)]
pub(crate) struct TemplateOverride {
    /// The target's `pkg-url` template, when overridden.
    pub(crate) pkg_url: Option<String>,
    /// The target's `bin-dir` template, when overridden.
    pub(crate) bin_dir: Option<String>,
}

/// The manifest facts the oracle renders from.
pub(crate) struct ManifestFacts {
    /// The manifest's `[package].name`.
    pub(crate) package_name: String,
    /// The manifest's user-facing `[[bin]].name`.
    pub(crate) bin_name: String,
    /// The default `pkg-url` template.
    pub(crate) pkg_url: String,
    /// The default `bin-dir` template.
    pub(crate) bin_dir: String,
    /// Per-target binstall template overrides.
    pub(crate) overrides: BTreeMap<String, TemplateOverride>,
}

/// Load the release manifest for `binary`.
fn load_manifest(binary: ReleaseBinary) -> toml::Table {
    let Ok(manifest) = binstall_metadata::load_cargo_toml_from(manifest_for(binary).as_std_path())
    else {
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
/// The user-facing binary is the single `[[bin]]` entry without
/// `required-features`; the installer's helper binaries all carry it.
fn user_bin_name(manifest: &toml::Table) -> String {
    let Some(bins) = manifest.get("bin").and_then(Value::as_array) else {
        panic!("the release manifest needs [[bin]] entries");
    };
    let names: Vec<&str> = bins
        .iter()
        .filter(|entry| entry.get("required-features").is_none())
        .map(|entry| {
            let Some(name) = entry.get("name").and_then(Value::as_str) else {
                panic!("every ungated [[bin]] entry needs a name");
            };
            name
        })
        .collect();
    let [name] = names.as_slice() else {
        panic!(
            "the release manifest needs exactly one ungated [[bin]] entry, found {}",
            names.len()
        );
    };
    (*name).to_owned()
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

/// Read one optional string template from a binstall table.
fn optional_template(table: &toml::Table, key: &str) -> Option<String> {
    table.get(key).map(|value| {
        let Some(template) = value.as_str() else {
            panic!("the binstall {key} must be a string");
        };
        template.to_owned()
    })
}

/// Read every target's binstall template overrides.
fn template_overrides(table: &toml::Table) -> BTreeMap<String, TemplateOverride> {
    let Some(overrides) = table.get("overrides").and_then(Value::as_table) else {
        return BTreeMap::new();
    };
    overrides
        .iter()
        .map(|(target, value)| {
            let Some(override_table) = value.as_table() else {
                panic!("the binstall override for {target} must be a table");
            };
            let templates = TemplateOverride {
                pkg_url: optional_template(override_table, "pkg-url"),
                bin_dir: optional_template(override_table, "bin-dir"),
            };
            (target.clone(), templates)
        })
        .collect()
}

/// Build manifest facts from an already parsed manifest table.
pub(crate) fn manifest_facts_from(manifest: &toml::Table) -> ManifestFacts {
    let Ok(table) = binstall_metadata::extract_binstall_table(manifest) else {
        panic!("the release manifest needs a binstall table");
    };
    ManifestFacts {
        package_name: package_name(manifest),
        bin_name: user_bin_name(manifest),
        pkg_url: pkg_url_template(&table),
        bin_dir: bin_dir_template(&table),
        overrides: template_overrides(&table),
    }
}

/// Read the package name, user binary name, and templates from a manifest.
///
/// Every read panics with `let-else` rather than `expect`, so Clippy's
/// `expect_used` and `no_expect_outside_tests` stay clean outside tests.
pub(crate) fn manifest_facts(binary: ReleaseBinary) -> ManifestFacts {
    manifest_facts_from(&load_manifest(binary))
}

/// Select the effective `pkg-url` template for `target`.
pub(crate) fn pkg_url_for<'a>(facts: &'a ManifestFacts, target: &TargetTriple) -> &'a str {
    facts
        .overrides
        .get(target.as_str())
        .and_then(|templates| templates.pkg_url.as_deref())
        .unwrap_or(&facts.pkg_url)
}

/// Select the effective `bin-dir` template for `target`.
pub(crate) fn bin_dir_for<'a>(facts: &'a ManifestFacts, target: &TargetTriple) -> &'a str {
    facts
        .overrides
        .get(target.as_str())
        .and_then(|templates| templates.bin_dir.as_deref())
        .unwrap_or(&facts.bin_dir)
}

/// Iterate the ten `(binary, target)` pairs the release builds.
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

/// Find the first `(left, right)` pair where `left` prefixes `right`.
///
/// Checking every ordered pair rejects a prefix relation in either direction
/// and treats duplicate prefixes as a collision.
pub(crate) fn prefix_collision(prefixes: &[String]) -> Option<(&str, &str)> {
    prefixes.iter().enumerate().find_map(|(left_index, left)| {
        prefixes
            .iter()
            .enumerate()
            .find(|(right_index, right)| {
                *right_index != left_index && right.starts_with(left.as_str())
            })
            .map(|(_, right)| (left.as_str(), right.as_str()))
    })
}

/// Assert no element of `prefixes` is a prefix of another, and all differ.
pub(crate) fn assert_prefix_free(prefixes: &[String]) {
    if let Some((left, right)) = prefix_collision(prefixes) {
        panic!("{left:?} is a prefix of {right:?}, so their assets could collide");
    }
}
