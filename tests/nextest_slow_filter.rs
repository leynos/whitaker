//! Guards the installer test classifier that keeps slow integration tests out
//! of the default nextest profile.
//!
//! `.config/nextest.toml` excludes slow binaries with one clause scoped to the
//! installer package, `package(whitaker-installer) & binary(/^slow_/)`, so a
//! slow installer test is excluded by naming its file `slow_<name>.rs`; no
//! list in the configuration has to change, and an unrelated workspace target
//! named `slow_*` stays eligible. What makes that safe across edits is a
//! declaration in the source itself, because a rename or a split is exactly
//! the edit a name-based filter cannot observe.
//!
//! The convention has two halves, both enforced here:
//!
//! - every installer test target declares its class, `nextest-slow` or `nextest-fast`, and the
//!   declaration agrees with the binary name and the prefix; and
//! - the set of discovered targets is pinned, so a target Cargo adds or loses without a matching
//!   change fails by name rather than by silence.
//!
//! Cargo's own discovery rules are modelled rather than approximated. A test
//! target is a direct `tests/*.rs` file, a `tests/<dir>/main.rs` (named after
//! the directory), or an explicit `[[test]]` entry, and dotfiles are skipped.
//! That closes the gap where a split into `tests/extra_part/main.rs` would be
//! a real binary the prefix filter never sees.
//!
//! Run via `make test`.

#[path = "nextest_slow_filter/cases.rs"]
mod cases;
#[path = "nextest_slow_filter/classifier.rs"]
mod classifier;
#[path = "nextest_slow_filter/discovery.rs"]
mod discovery;
#[path = "nextest_slow_filter/discovery_tests.rs"]
mod discovery_tests;
#[path = "nextest_slow_filter/filter.rs"]
mod filter;
#[path = "nextest_slow_filter/manifest.rs"]
mod manifest;
#[path = "nextest_slow_filter/markers.rs"]
mod markers;
#[path = "nextest_slow_filter/support.rs"]
mod support;

use camino::Utf8PathBuf;
use cap_std::{ambient_authority, fs_utf8::Dir};

use self::{
    classifier::{convention_violations, precedence_violation},
    discovery::{TestTarget, cargo_test_targets},
    manifest::{
        declared_test_targets_from,
        disables_test_auto_discovery,
        package_name,
        read_manifest,
    },
    markers::{Classification, EXPECTED_TEST_TARGETS, SLOW_MARKER},
};

/// The configuration that defines the nextest profiles.
const NEXTEST_CONFIG: &str = ".config/nextest.toml";

/// The installer package root, relative to the workspace.
const INSTALLER_ROOT: &str = "installer";

/// Return the repository root the test binary was built in.
fn repository_root() -> Utf8PathBuf { Utf8PathBuf::from(env!("CARGO_MANIFEST_DIR")) }

/// Open the repository root as the capability the checks read through.
fn open_repository(root: &camino::Utf8Path) -> Result<Dir, String> {
    Dir::open_ambient_dir(root, ambient_authority())
        .map_err(|error| format!("cannot open repository root {root}: {error}"))
}

/// Return the default profile's filter expression.
fn default_filter(root: &Dir) -> Result<String, String> {
    let text = root
        .read_to_string(NEXTEST_CONFIG)
        .map_err(|error| format!("cannot read {NEXTEST_CONFIG}: {error}"))?;
    let config: toml::Value = toml::from_str(&text)
        .map_err(|error| format!("{NEXTEST_CONFIG} is not valid TOML: {error}"))?;

    config
        .get("profile")
        .and_then(|profiles| profiles.get("default"))
        .and_then(|profile| profile.get("default-filter"))
        .and_then(toml::Value::as_str)
        .map(str::to_owned)
        .ok_or_else(|| format!("{NEXTEST_CONFIG} declares no profile.default.default-filter"))
}

/// Check the classifier against the repository's own installer tests.
#[test]
fn every_installer_test_declares_its_classification_and_matches_its_prefix() {
    let root_path = repository_root();
    let root = open_repository(&root_path).expect("the repository root must open");

    let filter = default_filter(&root).expect("the default profile must declare a default-filter");
    let targets = cargo_test_targets(&root, INSTALLER_ROOT)
        .expect("the installer test targets must be discoverable");

    let mut violations = convention_violations(&targets, &filter);
    violations.extend(precedence_violation(&targets, EXPECTED_TEST_TARGETS));

    assert!(
        violations.is_empty(),
        "the installer test convention is broken:\n{}",
        violations.join("\n")
    );
    assert!(
        targets
            .iter()
            .any(|target| target.classification == Classification::Slow),
        "no installer test declares itself slow with the `{SLOW_MARKER}` marker, so this guard \
         would pass without checking anything"
    );
}

/// The installer manifest must leave test discovery to Cargo's layout scan.
///
/// Cargo discovers a target from the layout, but a `[[test]]` entry can name
/// any path and `[package] autotests = false` turns the layout scan off. Either
/// one lets the effective target set differ from the pinned inventory without
/// a check noticing. None apply today; requiring that state keeps a new entry
/// or a disabled scan a review event rather than a silent bypass.
#[test]
fn the_installer_manifest_leaves_test_discovery_to_the_layout() {
    let root_path = repository_root();
    let root = open_repository(&root_path).expect("the repository root must open");

    let manifest =
        read_manifest(&root, INSTALLER_ROOT).expect("the installer manifest must be readable");
    assert_eq!(
        package_name(&manifest).as_deref(),
        Some("whitaker-installer"),
        concat!(
            "the package clause in REQUIRED_DEFAULT_FILTER names `whitaker-installer`; a renamed ",
            "installer package would leave the slow-test exclusion pointing at nothing",
        )
    );
    let declared = declared_test_targets_from(&manifest);
    assert!(
        declared.is_empty(),
        "the installer manifest declares explicit test targets {declared:?}; a [[test]] entry can \
         name any path and would bypass the discovery scan, so remove the entry and rely on \
         Cargo's auto-discovered targets pinned in EXPECTED_TEST_TARGETS"
    );
    assert!(
        !disables_test_auto_discovery(&manifest),
        concat!(
            "the installer manifest sets `[package] autotests = false`, so Cargo's scan no longer ",
            "matches the pinned inventory; remove the setting",
        )
    );
}

/// Every slow installer target is excluded from the suite that lints tests.
///
/// The by-name exclusions in `dylint.toml` are a second place a renamed target
/// can fall out of step with the convention: the nextest filter would still
/// skip it, but the Whitaker suite would begin linting it.
#[test]
fn every_slow_installer_target_is_excluded_from_the_whitaker_suite() {
    let root_path = repository_root();
    let root = open_repository(&root_path).expect("the repository root must open");

    let targets = cargo_test_targets(&root, INSTALLER_ROOT)
        .expect("the installer test targets must be discoverable");
    let text = root
        .read_to_string("dylint.toml")
        .expect("dylint.toml must be readable");
    let dylint: toml::Value = toml::from_str(&text).expect("dylint.toml must be valid TOML");
    let excluded: Vec<&str> = dylint
        .get("no_std_fs_operations")
        .and_then(|table| table.get("excluded_crates"))
        .and_then(toml::Value::as_array)
        .expect("dylint.toml must declare [no_std_fs_operations] excluded_crates")
        .iter()
        .filter_map(toml::Value::as_str)
        .collect();

    let missing: Vec<&str> = targets
        .iter()
        .filter(|target| target.classification == Classification::Slow)
        .map(TestTarget::name)
        .filter(|name| !excluded.contains(name))
        .collect();
    assert!(
        missing.is_empty(),
        "slow installer targets {missing:?} are missing from dylint.toml's excluded_crates; the \
         nextest filter would skip them but the Whitaker suite would lint them"
    );
}
