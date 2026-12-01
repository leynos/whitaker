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

#[path = "nextest_slow_filter/classifier.rs"]
mod classifier;
#[path = "nextest_slow_filter/discovery.rs"]
mod discovery;
#[path = "nextest_slow_filter/manifest.rs"]
mod manifest;
#[path = "nextest_slow_filter/markers.rs"]
mod markers;

use camino::Utf8PathBuf;
use cap_std::{ambient_authority, fs_utf8::Dir};

use self::{
    classifier::{convention_violations, precedence_violation},
    discovery::{TestTarget, cargo_test_targets, discover_test_targets},
    manifest::{
        declared_test_targets_from,
        disables_test_auto_discovery,
        package_name,
        read_manifest,
    },
    markers::{
        Classification,
        EXPECTED_TEST_TARGETS,
        FAST_MARKER,
        REQUIRED_DEFAULT_FILTER,
        SLOW_MARKER,
    },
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
        "the package clause in REQUIRED_DEFAULT_FILTER names `whitaker-installer`; a renamed \
         installer package would leave the slow-test exclusion pointing at nothing"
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
        "the installer manifest sets `[package] autotests = false`, so Cargo's scan no longer \
         matches the pinned inventory; remove the setting"
    );
}

/// Return the sole violation, failing when the count is not exactly one.
fn single_violation<'a>(violations: &'a [String], context: &str) -> &'a str {
    match violations {
        [only] => only,
        _ => panic!("{context}; got {violations:?}"),
    }
}

/// One case in the classification regression table: the inputs and every
/// fragment each message must contain.
type ClassificationCase = (
    &'static [(&'static str, Classification)],
    &'static [&'static str],
);

/// Every way a target's declaration can disagree with its prefix.
///
/// The table keeps the cases readable as a truth table rather than a run of
/// near-identical functions. Each row names the target and every fragment its
/// single message must contain, so a rename that drops the offending name from
/// the diagnostic fails even when the marker text survives.
const CLASSIFICATION_CASES: &[ClassificationCase] = &[
    (&[("extra", Classification::Slow)], &["extra"]),
    (
        &[
            ("slow_extra", Classification::Slow),
            ("extra_part", Classification::Slow),
        ],
        &["extra_part"],
    ),
    (
        &[
            ("slow_extra", Classification::Slow),
            ("extra_part", Classification::Undeclared),
        ],
        &["extra_part", FAST_MARKER],
    ),
    (
        &[("new_slow_test", Classification::Undeclared)],
        &["new_slow_test", SLOW_MARKER],
    ),
    (
        &[("slow_extra", Classification::Undeclared)],
        &["slow_extra", SLOW_MARKER],
    ),
    (
        &[("slow_extra", Classification::Fast)],
        &["slow_extra", FAST_MARKER],
    ),
];

/// A rename, split, contradiction, or missing declaration is reported by name.
#[rstest::rstest]
#[case::renamed_slow_test(0)]
#[case::split_keeping_the_marker(1)]
#[case::split_without_a_declaration(2)]
#[case::new_undeclared_test(3)]
#[case::prefixed_without_the_marker(4)]
#[case::prefixed_fast_test(5)]
fn a_misdeclared_target_is_reported(#[case] index: usize) {
    let (entries, needles) = CLASSIFICATION_CASES
        .get(index)
        .copied()
        .expect("every case index names a row");
    let targets: Vec<TestTarget> = entries
        .iter()
        .map(|(name, classification)| TestTarget::relative(name, *classification))
        .collect();
    let violations = convention_violations(&targets, REQUIRED_DEFAULT_FILTER);
    let violation = single_violation(&violations, "the mistake must be reported exactly once");
    for needle in needles {
        assert!(
            violation.contains(needle),
            "the failure must mention `{needle}`; got {violation:?}"
        );
    }
}

/// A conforming set, including an ordinary fast test, has no violations.
#[test]
fn a_conforming_set_has_no_violations() {
    let targets = [
        TestTarget::relative("slow_extra", Classification::Slow),
        TestTarget::relative("fast_test", Classification::Fast),
    ];
    let violations = convention_violations(&targets, REQUIRED_DEFAULT_FILTER);
    assert!(
        violations.is_empty(),
        "a conforming set must not be reported; got {violations:?}"
    );
}

/// A filter that no longer carries the anchored prefix clause is reported.
#[test]
fn a_filter_without_the_anchored_prefix_clause_is_reported() {
    let violations = convention_violations(&[], "not (binary(slow_cli) | kind(example))");
    let violation = single_violation(&violations, "the filter change must be reported");
    assert!(
        violation.contains("default profile filter"),
        "the failure must identify the filter; got {violation:?}"
    );
}

/// A workspace-wide prefix clause would skip an unrelated target by name.
#[test]
fn an_unscoped_prefix_filter_is_reported() {
    let violations = convention_violations(&[], "not (binary(/^slow_/) | kind(example))");
    let violation = single_violation(&violations, "an unscoped filter must be reported");
    assert!(
        violation.contains("default profile filter"),
        "the failure must identify the filter; got {violation:?}"
    );
}

/// `[package] autotests = false` is rejected; an omitted setting is accepted.
#[test]
fn autotests_false_is_reported_and_an_omitted_setting_is_accepted() {
    let disabled: toml::Value =
        toml::from_str("[package]\nname = \"p\"\nautotests = false\n").expect("sample manifest");
    let omitted: toml::Value =
        toml::from_str("[package]\nname = \"p\"\n").expect("sample manifest");
    assert!(
        disables_test_auto_discovery(&disabled),
        "autotests = false must be rejected because Cargo's layout scan no longer runs"
    );
    assert!(
        !disables_test_auto_discovery(&omitted),
        "an omitted autotests setting must be accepted"
    );
}

/// A directory target whose source is `<dir>/main.rs` is named after its
/// directory, so a directory named `main` is still reported and excluded.
#[test]
fn a_directory_target_uses_its_directory_name() {
    let target = TestTarget::directory("slow_extra", Classification::Slow);
    assert_eq!(
        target.name(),
        "slow_extra",
        "a directory target's binary name is its directory name"
    );
    assert!(
        convention_violations(&[target], REQUIRED_DEFAULT_FILTER).is_empty(),
        "a correctly classified directory target must pass"
    );
}

/// A directory target that loses the prefix is reported like a file target.
#[test]
fn a_directory_target_without_the_prefix_is_reported() {
    let target = TestTarget::directory("extra_part", Classification::Slow);
    let violations = convention_violations(&[target], REQUIRED_DEFAULT_FILTER);
    let violation = single_violation(&violations, "an unprefixed directory target is wrong");
    assert!(
        violation.contains("extra_part"),
        "the failure must name the directory target; got {violation:?}"
    );
}

/// The discovery regression: an undeclared `tests/*/main.rs` split is found.
///
/// This is the case a root-level `*.rs` scan misses, and it drives the real
/// [`discover_test_targets`] over a fixture tree rather than constructing a
/// list. If directory discovery stopped working, only `slow_extra.rs` would be
/// reported and the split would pass unremarked.
#[test]
fn an_undeclared_directory_target_main_rs_is_discovered_and_reported() {
    let (_directory, root) = fixture_root().expect("the fixture root must open");
    write_fixture(
        &root,
        "pkg/tests/slow_extra.rs",
        "//! Declared slow.\n//! nextest-slow\n",
    )
    .expect("the slow fixture source must be written");
    write_fixture(
        &root,
        "pkg/tests/extra_part/main.rs",
        "//! A split part that declares nothing.\n",
    )
    .expect("the split fixture source must be written");
    write_fixture(
        &root,
        "pkg/tests/support_module/mod.rs",
        "//! A support module.\n",
    )
    .expect("the support fixture source must be written");

    let targets = discover_test_targets(&root, "pkg/tests")
        .expect("the fixture tests directory must be discoverable");
    let names: Vec<&str> = targets.iter().map(TestTarget::name).collect();
    assert_eq!(
        names,
        vec!["extra_part", "slow_extra"],
        "discovery must report the directory target by its directory name and ignore a module \
         directory with no main.rs"
    );

    let violations = convention_violations(&targets, REQUIRED_DEFAULT_FILTER);
    let violation = single_violation(
        &violations,
        "the undeclared directory split must be reported",
    );
    assert!(
        violation.contains("extra_part") && violation.contains("pkg/tests/extra_part/main.rs"),
        "the failure must name the directory target and its path; got {violation:?}"
    );
}

/// Build a temporary capability root for a discovery fixture.
fn fixture_root() -> Result<(tempfile::TempDir, Dir), String> {
    let directory = tempfile::tempdir()
        .map_err(|error| format!("cannot create the fixture directory: {error}"))?;
    let path = camino::Utf8Path::from_path(directory.path())
        .ok_or_else(|| "the fixture path must be UTF-8".to_owned())?;
    let root = open_repository(path)?;
    Ok((directory, root))
}

/// Write one fixture source, creating its parent directories.
fn write_fixture(root: &Dir, path: &str, contents: &str) -> Result<(), String> {
    if let Some(parent) = camino::Utf8Path::new(path).parent() {
        root.create_dir_all(parent)
            .map_err(|error| format!("cannot create {parent}: {error}"))?;
    }
    root.write(path, contents)
        .map_err(|error| format!("cannot write {path}: {error}"))
}

/// An explicit `[[test]]` entry is a bypass, so it is reported by name.
///
/// The explicit-entry path of [`declared_test_targets_from`] is what this models: an
/// entry names its own path, so it can sit outside the `tests` layout and the
/// prefix filter would never match it. The repository relies on auto-discovery,
/// so any entry is a review event rather than something to classify silently.
#[test]
fn an_explicit_test_entry_is_reported_as_a_bypass() {
    let manifest: toml::Value = toml::from_str(
        r#"
[[test]]
name = "extra_part"
path = "tests/elsewhere.rs"
"#,
    )
    .expect("the sample manifest must parse");
    let declared = declared_test_targets_from(&manifest);
    assert_eq!(
        declared,
        vec!["extra_part".to_owned()],
        "an explicit entry must be reported by name"
    );
}

/// A pinned set that gains a target names the newcomer.
#[test]
fn additivity_names_a_new_target() {
    let targets = [
        TestTarget::relative("slow_extra", Classification::Slow),
        TestTarget::relative("brand_new", Classification::Fast),
    ];
    let reported = precedence_violation(&targets, &["slow_extra"]);
    let message = reported.expect("an added target must be reported");
    assert!(
        message.contains("brand_new"),
        "the failure must name the added target; got {message:?}"
    );
}

/// A pinned set that loses a target names the removal.
#[test]
fn subtraction_names_a_removed_target() {
    let targets = [TestTarget::relative("slow_extra", Classification::Slow)];
    let reported = precedence_violation(&targets, &["slow_extra", "removed_target"]);
    let message = reported.expect("a removed target must be reported");
    assert!(
        message.contains("removed_target"),
        "the failure must name the removed target; got {message:?}"
    );
}
