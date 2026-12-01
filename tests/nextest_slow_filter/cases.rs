//! Regression cases for the installer test classifier.
//!
//! The repository-level checks live in the parent module; these cases pose the
//! mistakes a rename, split, or manifest change makes and assert the exact
//! message each must produce. They are split out so the harness that reads the
//! repository stays within the file-size limit `AGENTS.md` sets.

use super::{
    classifier::{convention_violations, precedence_violation},
    discovery::TestTarget,
    filter::{Identity, selects},
    manifest::{declared_test_targets_from, disables_test_auto_discovery},
    markers::{Classification, FAST_MARKER, REQUIRED_DEFAULT_FILTER, SLOW_MARKER},
    support::single_violation,
};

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

/// Classification reads only the leading `//!` block, not the whole file.
///
/// A marker quoted in a test body, a fixture string, or a nested module cannot
/// flip a declaration in either direction.
#[test]
fn classification_reads_only_the_module_documentation() {
    let documented_fast_with_body_slow =
        "//! nextest-fast\n\nfn example() { let _ = \"nextest-slow\"; }\n";
    assert_eq!(
        Classification::of(documented_fast_with_body_slow),
        Classification::Fast,
        "a marker quoted in the body must not change the declared class"
    );

    let undocumented_with_body_fast =
        "//! no marker here\n\nfn example() { let _ = \"nextest-fast\"; }\n";
    assert_eq!(
        Classification::of(undocumented_with_body_fast),
        Classification::Undeclared,
        "a marker quoted in the body must not declare a fast target"
    );
}

/// The pinned filter scopes the prefix to the installer package.
///
/// Evaluating the expression against concrete identities shows the guarantee
/// the string equality alone cannot: an unrelated `slow_*` target in another
/// package stays eligible, while the installer's slow binaries and examples do
/// not.
#[test]
fn the_pinned_filter_scopes_the_prefix_to_the_installer_package() {
    let installer_slow = Identity {
        package: "whitaker-installer",
        binary: "slow_cli",
        kind: "test",
    };
    assert!(
        !selects(REQUIRED_DEFAULT_FILTER, installer_slow)
            .expect("the pinned filter must be modelled"),
        "the installer's slow binary must be excluded"
    );

    let other_slow = Identity {
        package: "some-other-package",
        binary: "slow_parser",
        kind: "test",
    };
    assert!(
        selects(REQUIRED_DEFAULT_FILTER, other_slow).expect("the pinned filter must be modelled"),
        "an unrelated `slow_*` target must stay eligible"
    );

    let installer_fast = Identity {
        package: "whitaker-installer",
        binary: "behaviour_docs",
        kind: "test",
    };
    assert!(
        selects(REQUIRED_DEFAULT_FILTER, installer_fast)
            .expect("the pinned filter must be modelled"),
        "an ordinary installer test must stay eligible"
    );

    let example = Identity {
        package: "whitaker-installer",
        binary: "some-example",
        kind: "example",
    };
    assert!(
        !selects(REQUIRED_DEFAULT_FILTER, example).expect("the pinned filter must be modelled"),
        "Dylint fixture examples must stay excluded"
    );
}

/// Both markers in the leading documentation block are contradictory.
#[test]
fn both_documented_markers_are_undeclared() {
    assert_eq!(
        Classification::of("//! nextest-slow\n//! nextest-fast\n"),
        Classification::Undeclared,
        "declaring both classes must be reported, not guessed"
    );
}

/// A marker after the first non-documentation line does not declare a class.
#[test]
fn a_marker_after_the_first_non_documentation_line_is_undeclared() {
    assert_eq!(
        Classification::of("//! no marker here\n#![allow(dead_code)]\n//! nextest-fast\n"),
        Classification::Undeclared,
        "only the leading `//!` block may declare a class"
    );
}
