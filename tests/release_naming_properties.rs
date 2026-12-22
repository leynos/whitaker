//! Naming correspondence between the packager and the binstall tables.
//!
//! `cargo binstall` renders a manifest's `pkg-url` and `bin-dir` templates by
//! literal substitution, then looks for the archive that URL names and the
//! member that directory names. If the packager and a manifest ever disagree,
//! binstall requests a file that does not exist and falls back silently to a
//! source build. These tests pin `INV-NAME` for both executables: the
//! packager's names equal the independently rendered templates, read from the
//! real manifests rather than from the constants, so an edit to only one of
//! them fails. That is correspondence, not correctness: if both produce the
//! same wrong name, the comparison passes. The fixed-name tests pin the
//! expected names themselves.
//!
//! They also settle `INV-NAMESPACE`: the version-free prefixes of every release
//! asset are prefix-free, so by `L-PREFIX` no two assets collide whatever
//! version they carry. That matters because the release re-dispatch path
//! uploads with `--clobber`, which would silently replace a colliding asset.

mod release_naming_support;

use proptest::prelude::*;
use release_naming_support::{
    ManifestFacts,
    Substitutions,
    assert_prefix_free,
    bin_dir_for,
    dependency_prefixes,
    manifest_facts,
    manifest_facts_from,
    pairs,
    pkg_url_for,
    prefix_collision,
    render,
    version_free_prefix,
};
use whitaker_installer::{
    artefact::target::TargetTriple,
    dependency_binaries::{manifest_contents, parse_manifest},
    release_binary::ReleaseBinary,
    release_packaging::{archive_filename, binary_filename, inner_dir_name},
    release_version::ReleaseVersion,
};

/// Check one version against every rendered manifest template and packager name.
fn check_names_for_version(version: &str) -> Result<(), String> {
    let Ok(release) = ReleaseVersion::try_from(version) else {
        return Err(format!("generated version {version:?} is not admissible"));
    };
    for (binary, target) in pairs() {
        let facts = manifest_facts(binary);
        let values = Substitutions {
            name: &facts.package_name,
            bin: &facts.bin_name,
            version: release.as_str(),
            target: target.as_str(),
        };
        let archive = archive_filename(binary, &release, &target);
        let url = render(pkg_url_for(&facts, &target), values);
        let expected_url = format!(
            "https://github.com/leynos/whitaker/releases/download/v{}/{archive}",
            release.as_str()
        );
        if url != expected_url {
            return Err(format!(
                "{binary:?} {target:?}: URL {url} differs from expected {expected_url}"
            ));
        }
        let member = render(bin_dir_for(&facts, &target), values);
        let expected_member = format!(
            "{}/{}",
            inner_dir_name(binary, &release, &target),
            binary_filename(binary, &target)
        );
        if member != expected_member {
            return Err(format!(
                "{binary:?} {target:?}: member {member} differs from {expected_member}"
            ));
        }
    }
    Ok(())
}

/// Assert the rendered names match for one generated version.
fn assert_generated_version_names(version: &str) {
    let result = check_names_for_version(version);
    assert!(
        result.is_ok(),
        "generated version {version:?}: {}",
        result.err().unwrap_or_default()
    );
}

/// Generate major, minor, and patch numbers from 0 to 99,999 inclusive.
fn version_numbers() -> impl Strategy<Value = (u32, u32, u32)> {
    (0u32..100_000, 0u32..100_000, 0u32..100_000)
}

/// Generate plain `major.minor.patch` versions from 0–99,999 numbers.
fn plain_version() -> impl Strategy<Value = String> {
    version_numbers().prop_map(|(major, minor, patch)| format!("{major}.{minor}.{patch}"))
}

/// Generate 0–99,999 versions with a 1–10 character pre-release label over `[0-9A-Za-z.]`.
fn pre_release_version() -> impl Strategy<Value = String> {
    (version_numbers(), "[0-9A-Za-z.]{1,10}")
        .prop_map(|((major, minor, patch), label)| format!("{major}.{minor}.{patch}-{label}"))
}

/// Generate 0–99,999 versions with a 1–10 character build-metadata label over `[0-9A-Za-z.]`.
fn build_metadata_version() -> impl Strategy<Value = String> {
    (version_numbers(), "[0-9A-Za-z.]{1,10}")
        .prop_map(|((major, minor, patch), meta)| format!("{major}.{minor}.{patch}+{meta}"))
}

/// Generate 0–99,999 versions with 1–8 character pre-release and build labels over `[0-9A-Za-z.]`.
fn pre_release_build_version() -> impl Strategy<Value = String> {
    (version_numbers(), "[0-9A-Za-z.]{1,8}", "[0-9A-Za-z.]{1,8}").prop_map(
        |((major, minor, patch), pre, meta)| format!("{major}.{minor}.{patch}-{pre}+{meta}"),
    )
}

/// Check the enum names match the manifests' package and binary names.
#[test]
fn package_and_bin_names_match_the_manifests() {
    for binary in ReleaseBinary::ALL {
        let facts: ManifestFacts = manifest_facts(binary);
        assert_eq!(
            binary.package_name(),
            facts.package_name,
            "the enum's package name must equal the manifest's [package].name"
        );
        assert_eq!(
            binary.bin_name(),
            facts.bin_name,
            "the enum's binary name must equal the manifest's user-facing [[bin]].name"
        );
    }
}

/// Check the packager names match both manifests for every target pair.
#[test]
fn packager_names_match_both_manifests_for_every_pair() {
    let result = check_names_for_version("0.4.0");
    assert!(
        result.is_ok(),
        "0.4.0 templates must match every pair: {}",
        result.err().unwrap_or_default()
    );
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    /// Check plain versions render the manifest templates and packager names.
    #[test]
    fn names_track_the_templates_for_plain_versions(version in plain_version()) {
        assert_generated_version_names(&version);
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    /// Check pre-release versions render the manifest templates and packager names.
    #[test]
    fn names_track_the_templates_for_pre_release_versions(version in pre_release_version()) {
        assert_generated_version_names(&version);
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    /// Check build-metadata versions render the manifest templates and packager names.
    #[test]
    fn names_track_the_templates_for_build_metadata_versions(version in build_metadata_version()) {
        assert_generated_version_names(&version);
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    /// Check pre-release build versions render the manifest templates and packager names.
    #[test]
    fn names_track_the_templates_for_pre_release_build_versions(
        version in pre_release_build_version()
    ) {
        assert_generated_version_names(&version);
    }
}

/// Return the archive extension and executable suffix for `target`.
fn archive_extension_and_suffix(target: &TargetTriple) -> (&'static str, &'static str) {
    if target.is_windows() {
        ("zip", ".exe")
    } else {
        ("tgz", "")
    }
}

/// Assert the fixed-version names for one `(binary, target)` pair.
fn assert_fixed_pair_names(
    version: &str,
    release: &ReleaseVersion,
    binary: ReleaseBinary,
    target: &TargetTriple,
) {
    let facts = manifest_facts(binary);
    let (extension, suffix) = archive_extension_and_suffix(target);
    let expected_archive = format!("{}-{}-v{version}.{extension}", facts.package_name, target);
    assert_eq!(
        archive_filename(binary, release, target),
        expected_archive,
        "fixed row {version}: archive filename for {binary:?} {target:?}"
    );
    let expected_member = format!(
        "{}-{}-v{version}/{}{suffix}",
        facts.package_name, target, facts.bin_name
    );
    assert_eq!(
        format!(
            "{}/{}",
            inner_dir_name(binary, release, target),
            binary_filename(binary, target)
        ),
        expected_member,
        "fixed row {version}: member path for {binary:?} {target:?}"
    );
}

/// Assert the fixed literal rows render names for every pair.
fn assert_fixed_version_names(version: &str, release: &ReleaseVersion) {
    let result = check_names_for_version(version);
    assert!(
        result.is_ok(),
        "fixed version {version}: {}",
        result.err().unwrap_or_default()
    );
    for (binary, target) in pairs() {
        assert_fixed_pair_names(version, release, binary, &target);
    }
}

/// Check fixed literal versions render the expected archive and member names.
#[test]
fn fixed_versions_render_expected_names() {
    for version in ["0.0.0", "0.4.0", "10.20.30-rc.1+build.5"] {
        let release = ReleaseVersion::try_from(version).expect("fixed version is admissible");
        assert_fixed_version_names(version, &release);
    }
}

/// Check every release asset prefix is prefix-free.
#[test]
fn release_prefixes_are_prefix_free() {
    let derived_dependency_prefixes = dependency_prefixes();
    let dependencies =
        parse_manifest(manifest_contents()).expect("embedded dependency manifest must parse");
    assert_eq!(
        derived_dependency_prefixes.len(),
        dependencies.len() * TargetTriple::supported().len(),
        "every manifest dependency and target must contribute one prefix"
    );
    let mut prefixes: Vec<String> = pairs()
        .map(|(binary, target)| version_free_prefix(binary, &target))
        .collect();
    prefixes.extend(derived_dependency_prefixes);
    // The Clippy snapshot bundle shares the release namespace.
    prefixes.push(String::from("whitaker-clippy-snapshot-"));
    assert_prefix_free(&prefixes);
}

/// Check the shared collision detector rejects a nested prefix pair.
#[test]
fn the_prefix_check_rejects_a_nested_pair() {
    let nested = vec![
        String::from("whitaker-"),
        String::from("whitaker-installer-"),
    ];
    assert_eq!(
        prefix_collision(&nested),
        Some(("whitaker-", "whitaker-installer-")),
        "the collision detector must name the nested pair"
    );
}

/// Check a target beginning `installer-` is reported as a colliding prefix.
///
/// Such a target would make the CLI prefix nest under the installer prefix.
#[test]
fn a_target_starting_with_installer_is_rejected_by_the_prefix_check() {
    let target = "installer-x86_64-unknown-linux-gnu";
    let cli = format!("whitaker-{target}-");
    let installer = String::from("whitaker-installer-");
    assert_eq!(
        prefix_collision(&[cli.clone(), installer.clone()]),
        Some((installer.as_str(), cli.as_str())),
        "a target starting with installer- must collide with the installer prefix"
    );
}

/// Check target overrides supply both templates and top-level values fall back.
#[test]
fn target_overrides_apply_to_both_templates() {
    let manifest: toml::Table = r#"
[package]
name = "whitaker"

[package.metadata.binstall]
pkg-url = "base-url/{name}-{target}-v{version}.tgz"
bin-dir = "{name}-{target}-v{version}/{bin}"

[package.metadata.binstall.overrides.x86_64-pc-windows-msvc]
pkg-url = "override-url/{name}-{target}-v{version}.zip"
bin-dir = "other/whitaker.exe"

[[bin]]
name = "whitaker"
"#
    .parse()
    .expect("the synthetic manifest must parse");
    let facts = manifest_facts_from(&manifest);
    let windows = TargetTriple::try_from("x86_64-pc-windows-msvc").expect("valid target");
    assert_eq!(
        pkg_url_for(&facts, &windows),
        "override-url/{name}-{target}-v{version}.zip",
        "the Windows pkg-url override must be selected"
    );
    assert_eq!(
        bin_dir_for(&facts, &windows),
        "other/whitaker.exe",
        "the Windows bin-dir override must be selected"
    );
    let linux = TargetTriple::try_from("x86_64-unknown-linux-gnu").expect("valid target");
    assert_eq!(
        pkg_url_for(&facts, &linux),
        "base-url/{name}-{target}-v{version}.tgz",
        "non-overridden targets must use the top-level pkg-url"
    );
    assert_eq!(
        bin_dir_for(&facts, &linux),
        "{name}-{target}-v{version}/{bin}",
        "non-overridden targets must use the top-level bin-dir"
    );
}
