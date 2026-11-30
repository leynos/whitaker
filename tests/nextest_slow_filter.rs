//! Guards the installer test classifier that keeps slow integration tests out
//! of the default nextest profile.
//!
//! `.config/nextest.toml` excludes slow binaries with one regex clause,
//! `binary(/^slow_/)`, so a slow installer test is excluded by naming its file
//! `slow_<name>.rs`; no list in the configuration has to change. What makes
//! that safe across edits is a declaration in the source itself, because a
//! rename or a split is exactly the edit a name-based filter cannot observe.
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
    manifest::{declared_test_targets, declared_test_targets_from},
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

/// The explicit `[[test]]` entries the installer manifest declares.
///
/// Cargo discovers a target from the layout, but a manifest entry can name any
/// path, so it is the one way a target can bypass a directory scan. None exist
/// today; requiring the empty set keeps a new entry a review event rather than
/// a silent bypass.
#[test]
fn the_installer_manifest_declares_no_explicit_test_targets() {
    let root_path = repository_root();
    let root = open_repository(&root_path).expect("the repository root must open");

    let declared = declared_test_targets(&root, INSTALLER_ROOT)
        .expect("the installer manifest must be readable");
    assert!(
        declared.is_empty(),
        "the installer manifest declares explicit test targets {declared:?}; a [[test]] entry can \
         name any path and would bypass the discovery scan, so add it to the classifier's pinned \
         set instead"
    );
}

/// Return the sole violation, failing when the count is not exactly one.
fn single_violation<'a>(violations: &'a [String], context: &str) -> &'a str {
    match violations {
        [only] => only,
        _ => panic!("{context}; got {violations:?}"),
    }
}

/// A renamed slow test keeps its marker but loses the prefix.
#[test]
fn a_renamed_slow_test_that_keeps_the_marker_is_reported() {
    let targets = [TestTarget::relative("extra", Classification::Slow)];
    let violations = convention_violations(&targets, REQUIRED_DEFAULT_FILTER);
    let violation = single_violation(
        &violations,
        "a slow declaration without the prefix must be reported exactly once",
    );
    assert!(
        violation.contains("extra"),
        "the failure must name the offending file; got {violation:?}"
    );
}

/// A split adds an unprefixed part that keeps the slow marker.
#[test]
fn a_split_with_an_unprefixed_marked_part_is_reported() {
    let targets = [
        TestTarget::relative("slow_extra", Classification::Slow),
        TestTarget::relative("extra_part", Classification::Slow),
    ];
    let violations = convention_violations(&targets, REQUIRED_DEFAULT_FILTER);
    let violation = single_violation(&violations, "only the unprefixed split part is wrong");
    assert!(
        violation.contains("extra_part"),
        "the failure must name the split part; got {violation:?}"
    );
}

/// A split whose unprefixed part carries no declaration is still reported.
#[test]
fn a_split_with_an_undeclared_part_is_reported() {
    let targets = [
        TestTarget::relative("slow_extra", Classification::Slow),
        TestTarget::relative("extra_part", Classification::Undeclared),
    ];
    let violations = convention_violations(&targets, REQUIRED_DEFAULT_FILTER);
    let violation = single_violation(&violations, "the undeclared split part must be reported");
    assert!(
        violation.contains("extra_part") && violation.contains(FAST_MARKER),
        "the failure must name the split part and the marker it needs; got {violation:?}"
    );
}

/// A new slow test that never declares itself is reported.
#[test]
fn a_new_undeclared_test_is_reported() {
    let targets = [TestTarget::relative(
        "new_slow_test",
        Classification::Undeclared,
    )];
    let violations = convention_violations(&targets, REQUIRED_DEFAULT_FILTER);
    let violation = single_violation(&violations, "an undeclared test must be reported");
    assert!(
        violation.contains("new_slow_test"),
        "the failure must name the undeclared test; got {violation:?}"
    );
}

/// A prefixed file without the slow marker cannot survive a later rename.
#[test]
fn a_prefixed_test_without_the_marker_is_reported() {
    let targets = [TestTarget::relative(
        "slow_extra",
        Classification::Undeclared,
    )];
    let violations = convention_violations(&targets, REQUIRED_DEFAULT_FILTER);
    let violation = single_violation(&violations, "a prefix without the marker must be reported");
    assert!(
        violation.contains(SLOW_MARKER),
        "the failure must name the marker the file needs; got {violation:?}"
    );
}

/// A fast-marked file that carries the prefix contradicts itself.
#[test]
fn a_prefixed_fast_test_is_reported() {
    let targets = [TestTarget::relative("slow_extra", Classification::Fast)];
    let violations = convention_violations(&targets, REQUIRED_DEFAULT_FILTER);
    let violation = single_violation(&violations, "a prefixed fast test must be reported");
    assert!(
        violation.contains(FAST_MARKER),
        "the failure must name the contradiction; got {violation:?}"
    );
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
/// The manifest branch of [`declared_test_targets`] is what this models: an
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
