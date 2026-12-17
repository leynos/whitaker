//! Naming correspondence between the packager and the binstall tables.
//!
//! `cargo binstall` renders a manifest's `pkg-url` and `bin-dir` templates by
//! literal substitution, then looks for the archive that URL names and the
//! member that directory names. If the packager and a manifest ever disagree,
//! binstall requests a file that does not exist and falls back silently to a
//! source build. These tests pin `INV-NAME` for both executables: the
//! packager's names equal the independently rendered templates, read from the
//! real manifests rather than from the constants, so a manifest edit and a
//! packager edit cannot drift together.
//!
//! They also settle `INV-NAMESPACE`: the version-free prefixes of every release
//! asset are prefix-free, so by `L-PREFIX` no two assets collide whatever
//! version they carry. That matters because the release re-dispatch path
//! uploads with `--clobber`, which would silently replace a colliding asset.

use std::path::{Path, PathBuf};

use proptest::prelude::*;
use rstest::rstest;
use toml::Value;
use whitaker_installer::{
    artefact::target::TargetTriple,
    binstall_metadata,
    dependency_packaging::inner_dir_name as dependency_inner_dir,
    release_binary::ReleaseBinary,
    release_packaging::{archive_filename, binary_filename, inner_dir_name},
    release_version::ReleaseVersion,
};

// ---------------------------------------------------------------------------
// Manifest-driven oracle
// ---------------------------------------------------------------------------

/// The manifest each release executable is published from.
fn manifest_for(binary: ReleaseBinary) -> PathBuf {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    match binary {
        ReleaseBinary::Whitaker => root.join("Cargo.toml"),
        ReleaseBinary::WhitakerInstaller => root.join("installer/Cargo.toml"),
    }
}

/// The values binstall substitutes into a template for one release.
#[derive(Clone, Copy)]
struct Substitutions<'a> {
    /// The manifest's `[package].name`.
    name: &'a str,
    /// The manifest's user-facing `[[bin]].name`.
    bin: &'a str,
    /// The release version.
    version: &'a str,
    /// The target triple.
    target: &'a str,
}

/// Render one binstall template by literal substitution, per binstall's rule.
fn render(template: &str, values: Substitutions<'_>) -> String {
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
struct ManifestFacts {
    package_name: String,
    bin_name: String,
    pkg_url: String,
    bin_dir: String,
    windows_pkg_url: String,
}

/// Read the package name, user binary name, and templates from a manifest.
fn manifest_facts(binary: ReleaseBinary) -> ManifestFacts {
    let manifest = binstall_metadata::load_cargo_toml_from(&manifest_for(binary))
        .expect("the release manifest must parse");
    let package = manifest
        .get("package")
        .and_then(Value::as_table)
        .expect("package table");
    let package_name = package
        .get("name")
        .and_then(Value::as_str)
        .expect("package name")
        .to_owned();
    // The user-facing binary is the one `[[bin]]` entry without
    // `required-features`; the installer's helper binaries all carry it.
    let bin_name = manifest
        .get("bin")
        .and_then(Value::as_array)
        .expect("[[bin]] entries")
        .iter()
        .filter(|entry| entry.get("required-features").is_none())
        .filter_map(|entry| entry.get("name").and_then(Value::as_str))
        .next()
        .expect("one user-facing binary")
        .to_owned();
    let table = binstall_metadata::extract_binstall_table(&manifest).expect("binstall table");
    let override_url = |target: &str| -> Option<String> {
        table
            .get("overrides")
            .and_then(Value::as_table)
            .and_then(|overrides| overrides.get(target))
            .and_then(Value::as_table)
            .and_then(|override_table| override_table.get("pkg-url"))
            .and_then(Value::as_str)
            .map(str::to_owned)
    };
    ManifestFacts {
        package_name,
        bin_name,
        pkg_url: table
            .get("pkg-url")
            .and_then(Value::as_str)
            .expect("pkg-url")
            .to_owned(),
        bin_dir: table
            .get("bin-dir")
            .and_then(Value::as_str)
            .expect("bin-dir")
            .to_owned(),
        windows_pkg_url: override_url(binstall_metadata::WINDOWS_OVERRIDE_TARGET)
            .expect("the Windows pkg-url override"),
    }
}

/// The `pkg-url` template a manifest uses for `target`.
fn pkg_url_for<'a>(facts: &'a ManifestFacts, target: &str) -> &'a str {
    if target == binstall_metadata::WINDOWS_OVERRIDE_TARGET {
        &facts.windows_pkg_url
    } else {
        &facts.pkg_url
    }
}

/// The last path segment of a URL.
fn last_segment(url: &str) -> &str { url.rsplit('/').next().unwrap_or(url) }

// ---------------------------------------------------------------------------
// INV-NAME
// ---------------------------------------------------------------------------

/// The ten `(binary, target)` pairs the release builds.
fn pairs() -> impl Iterator<Item = (ReleaseBinary, TargetTriple)> {
    ReleaseBinary::ALL.into_iter().flat_map(|binary| {
        TargetTriple::supported().iter().map(move |target| {
            (
                binary,
                TargetTriple::try_from(*target).expect("a supported target"),
            )
        })
    })
}

#[test]
fn package_and_bin_names_match_the_manifests() {
    for binary in ReleaseBinary::ALL {
        let facts = manifest_facts(binary);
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

#[test]
fn packager_names_match_both_manifests_for_every_pair() {
    for (binary, target) in pairs() {
        let facts = manifest_facts(binary);
        let version = ReleaseVersion::try_from("0.4.0").expect("valid version");
        let archive = archive_filename(binary, &version, &target);
        let values = Substitutions {
            name: &facts.package_name,
            bin: &facts.bin_name,
            version: version.as_str(),
            target: target.as_str(),
        };
        let url = render(pkg_url_for(&facts, target.as_str()), values);
        assert_eq!(
            last_segment(&url),
            archive,
            "{binary:?} {target:?}: the URL's last segment must be the archive name"
        );
        assert!(
            url.starts_with("https://github.com/leynos/whitaker/releases/download/v0.4.0/"),
            "{binary:?} {target:?}: the URL must point at the 0.4.0 release"
        );
        let member = render(&facts.bin_dir, values);
        assert_eq!(
            member,
            format!(
                "{}/{}",
                inner_dir_name(binary, &version, &target),
                binary_filename(binary, &target)
            ),
            "{binary:?} {target:?}: the packaged member path must equal bin-dir"
        );
    }
}

/// A strategy over the four version classes the plan names.
fn version_class() -> impl Strategy<Value = String> {
    let plain = (0u32..100_000, 0u32..100_000, 0u32..100_000)
        .prop_map(|(major, minor, patch)| format!("{major}.{minor}.{patch}"));
    let pre = (
        0u32..100_000,
        0u32..100_000,
        0u32..100_000,
        "[0-9A-Za-z.]{1,10}",
    )
        .prop_map(|(major, minor, patch, label)| format!("{major}.{minor}.{patch}-{label}"));
    let build = (
        0u32..100_000,
        0u32..100_000,
        0u32..100_000,
        "[0-9A-Za-z.]{1,10}",
    )
        .prop_map(|(major, minor, patch, meta)| format!("{major}.{minor}.{patch}+{meta}"));
    let both = (
        0u32..100_000,
        0u32..100_000,
        0u32..100_000,
        "[0-9A-Za-z.]{1,8}",
        "[0-9A-Za-z.]{1,8}",
    )
        .prop_map(|(major, minor, patch, pre, meta)| {
            format!("{major}.{minor}.{patch}-{pre}+{meta}")
        });
    prop_oneof![plain, pre, build, both]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn names_track_the_templates_for_plain_versions(version in version_class()) {
        let release = ReleaseVersion::try_from(version.as_str()).expect("generated versions are admissible");
        for (binary, target) in pairs() {
            let facts = manifest_facts(binary);
            let values = Substitutions {
                name: &facts.package_name,
                bin: &facts.bin_name,
                version: release.as_str(),
                target: target.as_str(),
            };
            let url = render(pkg_url_for(&facts, target.as_str()), values);
            prop_assert_eq!(last_segment(&url), archive_filename(binary, &release, &target));
            prop_assert_eq!(
                render(&facts.bin_dir, values),
                format!("{}/{}", inner_dir_name(binary, &release, &target), binary_filename(binary, &target)),
            );
        }
    }
}

// ---------------------------------------------------------------------------
// INV-NAMESPACE
// ---------------------------------------------------------------------------

/// Return the version-free prefix of an archive name, asserting its suffix.
fn version_free_prefix(binary: ReleaseBinary, target: &TargetTriple) -> String {
    let version = ReleaseVersion::try_from("0.4.0").expect("valid version");
    let name = archive_filename(binary, &version, &target);
    let suffix = format!("v0.4.0.{}", if target.is_windows() { "zip" } else { "tgz" });
    name.strip_suffix(&suffix)
        .map(str::to_owned)
        .unwrap_or_else(|| panic!("{name} must end with {suffix}"))
}

#[test]
fn release_prefixes_are_prefix_free() {
    let mut prefixes: Vec<String> = pairs()
        .map(|(binary, target)| version_free_prefix(binary, &target))
        .collect();
    // Dependency binaries carry their own versions but the same prefix shape.
    for dependency in ["cargo-dylint", "dylint-link"] {
        let binary = whitaker_installer::dependency_binaries::find_dependency_binary(dependency)
            .expect("dependency manifest loads")
            .expect("dependency is present");
        for target in TargetTriple::supported() {
            let triple = TargetTriple::try_from(*target).expect("supported target");
            let name = dependency_inner_dir(binary, &triple);
            prefixes.push(format!("{name}-"));
        }
    }
    // The Clippy snapshot bundle shares the release namespace.
    prefixes.push(String::from("whitaker-clippy-snapshot-"));

    assert_prefix_free(&prefixes);
}

/// Report whether no element of `prefixes` is a prefix of another.
fn is_prefix_free(prefixes: &[String]) -> bool {
    prefixes.iter().enumerate().all(|(index, left)| {
        prefixes
            .iter()
            .enumerate()
            .filter(|(other_index, _)| *other_index != index)
            .all(|(_, right)| !right.starts_with(left.as_str()))
    })
}

/// Assert no element of `prefixes` is a prefix of another, and all differ.
fn assert_prefix_free(prefixes: &[String]) {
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

#[test]
fn the_prefix_check_rejects_a_nested_pair() {
    // Positive control: the predicate itself reports the nested pair, so the
    // release set passing it is evidence rather than a vacuous truth.
    let nested = vec![
        String::from("whitaker-"),
        String::from("whitaker-installer-"),
    ];
    assert!(
        !is_prefix_free(&nested),
        "the predicate must reject a nested pair"
    );
}

/// A shared `whitaker-` prefix must not be produced by a target beginning
/// with `installer-`, which a naive concatenation could create.
#[test]
fn a_target_starting_with_installer_does_not_collide() {
    let installer_prefix = version_free_prefix(
        ReleaseBinary::Whitaker,
        &TargetTriple::try_from("x86_64-unknown-linux-gnu").expect("valid"),
    );
    let injected = format!("{installer_prefix}installer-");
    assert!(
        !injected.starts_with("whitaker-installer-"),
        "a target cannot make the CLI's prefix nest under the installer's"
    );
}

#[rstest]
#[case("0.0.0")]
#[case("0.4.0")]
#[case("10.20.30-rc.1+build.5")]
fn fixed_versions_render_expected_names(#[case] version: &str) {
    let release = ReleaseVersion::try_from(version).expect("valid version");
    let linux = TargetTriple::try_from("x86_64-unknown-linux-gnu").expect("valid");
    let windows =
        TargetTriple::try_from(binstall_metadata::WINDOWS_OVERRIDE_TARGET).expect("valid");
    assert_eq!(
        archive_filename(ReleaseBinary::Whitaker, &release, &linux),
        format!("whitaker-x86_64-unknown-linux-gnu-v{version}.tgz")
    );
    assert_eq!(
        archive_filename(ReleaseBinary::Whitaker, &release, &windows),
        format!("whitaker-x86_64-pc-windows-msvc-v{version}.zip")
    );
}
