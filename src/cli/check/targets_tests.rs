//! Eligibility tests for the coverage listing.

use std::collections::BTreeMap;

use rstest::rstest;

use super::is_checked;
use crate::{
    cli::check::CargoOptions,
    ports::{PackageFacts, TargetFacts},
};

/// Build a package with the named targets, each `(name, kind)`.
///
/// Every target carries the default harness flags and no required
/// features; the eligibility cases that need otherwise build their own.
fn package(targets: &[(&str, &str)]) -> PackageFacts {
    PackageFacts {
        name: "app".to_owned(),
        version: "0.1.0".to_owned(),
        manifest_path: "/work/app/Cargo.toml".into(),
        targets: targets
            .iter()
            .map(|(name, kind)| TargetFacts {
                name: (*name).to_owned(),
                kinds: vec![(*kind).to_owned()],
                required_features: Vec::new(),
                has_test_harness: true,
            })
            .collect(),
        resolved_features: None,
        dependency_features: None,
    }
}

/// A package with only a library.
fn library() -> PackageFacts { package(&[("app", "lib")]) }

/// A package with a library and a binary named `tool`.
fn library_and_tool() -> PackageFacts { package(&[("app", "lib"), ("tool", "bin")]) }

/// A package with a library, an example and a benchmark.
fn with_example_and_bench() -> PackageFacts {
    package(&[("app", "lib"), ("demo", "example"), ("load", "bench")])
}

/// Report the eligibility of each package under each selector.
#[rstest]
#[case::default_library(library(), CargoOptions::default(), true)]
#[case::default_library_and_bin(library_and_tool(), CargoOptions::default(), true)]
#[case::all_targets(
    library(),
    CargoOptions { all_targets: true, ..CargoOptions::default() },
    true
)]
#[case::lib_matches(library(), CargoOptions { lib: true, ..CargoOptions::default() }, true)]
#[case::bins_reject_library(
    library(),
    CargoOptions { bins: true, ..CargoOptions::default() },
    false
)]
#[case::bins_match_binary(
    library_and_tool(),
    CargoOptions { bins: true, ..CargoOptions::default() },
    true
)]
#[case::named_bin_matches(
    library_and_tool(),
    CargoOptions { bin: vec!["tool".to_owned()], ..CargoOptions::default() },
    true
)]
#[case::named_bin_rejects(
    library(),
    CargoOptions { bin: vec!["tool".to_owned()], ..CargoOptions::default() },
    false
)]
#[case::named_bin_glob_matches(
    library_and_tool(),
    CargoOptions { bin: vec!["to*".to_owned()], ..CargoOptions::default() },
    true
)]
#[case::named_bin_glob_rejects(
    library_and_tool(),
    CargoOptions { bin: vec!["other*".to_owned()], ..CargoOptions::default() },
    false
)]
#[case::tests_follow_the_harness_flag(
    library(),
    CargoOptions { tests: true, ..CargoOptions::default() },
    true
)]
#[case::named_test_rejects_library(
    library(),
    CargoOptions { test: vec!["smoke".to_owned()], ..CargoOptions::default() },
    false
)]
#[case::examples_need_an_example(
    library(),
    CargoOptions { examples: true, ..CargoOptions::default() },
    false
)]
#[case::examples_match(
    with_example_and_bench(),
    CargoOptions { examples: true, ..CargoOptions::default() },
    true
)]
#[case::named_example_matches(
    with_example_and_bench(),
    CargoOptions { example: vec!["demo".to_owned()], ..CargoOptions::default() },
    true
)]
#[case::benches_follow_the_harness_flag(
    library(),
    CargoOptions { benches: true, ..CargoOptions::default() },
    true
)]
#[case::benches_match(
    with_example_and_bench(),
    CargoOptions { benches: true, ..CargoOptions::default() },
    true
)]
#[case::named_bench_matches(
    with_example_and_bench(),
    CargoOptions { bench: vec!["load".to_owned()], ..CargoOptions::default() },
    true
)]
fn target_selectors_decide_eligibility(
    #[case] package: PackageFacts,
    #[case] options: CargoOptions,
    #[case] expected: bool,
) {
    assert_eq!(
        is_checked(&package, &options),
        Some(expected),
        "eligibility for {options:?}"
    );
}

/// A target can turn its test harness off.
#[test]
fn a_disabled_test_harness_does_not_make_a_package_eligible() {
    let mut package = library();
    for target in &mut package.targets {
        target.has_test_harness = false;
    }
    let options = CargoOptions {
        tests: true,
        ..CargoOptions::default()
    };

    assert_eq!(
        is_checked(&package, &options),
        Some(false),
        "a package with no remaining test harness has no work"
    );
}

/// Keep a package whose facts carry no target information.
#[rstest]
#[case::default(CargoOptions::default())]
#[case::bins(CargoOptions { bins: true, ..CargoOptions::default() })]
fn missing_target_facts_do_not_hide_coverage(#[case] options: CargoOptions) {
    let package = PackageFacts {
        name: "app".to_owned(),
        version: "0.1.0".to_owned(),
        manifest_path: "/work/app/Cargo.toml".into(),
        targets: Vec::new(),
        resolved_features: None,
        dependency_features: None,
    };

    assert_eq!(
        is_checked(&package, &options),
        Some(true),
        "unknown targets must not exclude a package, got {options:?}"
    );
}

/// Required features gate a target exactly as they gate Cargo.
///
/// The enabled set is Cargo's resolved answer, so the options' feature flags
/// are irrelevant here: Cargo already applied them when it resolved the graph.
#[rstest]
#[case::disabled(Some(Vec::<String>::new()), Some(false))]
#[case::enabled(Some(vec!["cli".to_owned()]), Some(true))]
#[case::unresolved(None, None)]
fn required_features_gate_a_target(
    #[case] resolved: Option<Vec<String>>,
    #[case] expected: Option<bool>,
) {
    let mut package = package(&[("tool", "bin")]);
    package.resolved_features = resolved;
    if let Some(target) = package.targets.first_mut() {
        target.required_features = vec!["cli".to_owned()];
    }

    assert_eq!(
        is_checked(&package, &CargoOptions::default()),
        expected,
        "a required feature must gate the target against Cargo's resolved set"
    );
}

/// A named selector matches its own target kind, not the aggregate one.
#[rstest]
#[case::named_test_matches(
        &[("app", "lib"), ("smoke", "test")],
        CargoOptions { test: vec!["smoke".to_owned()], ..CargoOptions::default() },
        true
    )]
#[case::named_test_ignores_the_library(
        &[("app", "lib"), ("smoke", "test")],
        CargoOptions { test: vec!["app".to_owned()], ..CargoOptions::default() },
        false
    )]
#[case::named_bench_matches(
        &[("app", "lib"), ("load", "bench")],
        CargoOptions { bench: vec!["load".to_owned()], ..CargoOptions::default() },
        true
    )]
#[case::named_bench_ignores_the_library(
        &[("load", "lib")],
        CargoOptions { bench: vec!["load".to_owned()], ..CargoOptions::default() },
        false
    )]
fn a_named_selector_matches_only_its_own_kind(
    #[case] targets: &[(&str, &str)],
    #[case] options: CargoOptions,
    #[case] expected: bool,
) {
    assert_eq!(
        is_checked(&package(targets), &options),
        Some(expected),
        "a named selector must not reach another kind: {options:?}"
    );
}

/// A package-qualified requirement follows the dependency's features.
///
/// Cargo enables `lib_dep/extra` when any dependency edge activates that
/// feature; the dependency's resolved set carries the answer. A qualifier the
/// resolution does not report names a dependency Cargo did not activate, so
/// the target is skipped.
#[rstest]
#[case::enabled(
    Some(BTreeMap::from([("lib_dep".to_owned(), vec!["extra".to_owned()])])),
    Some(true)
)]
#[case::disabled(
    Some(BTreeMap::from([("lib_dep".to_owned(), Vec::new())])),
    Some(false)
)]
#[case::unactivated(Some(BTreeMap::new()), Some(false))]
#[case::unresolved(None, None)]
fn a_qualified_requirement_follows_the_dependency(
    #[case] dependencies: Option<BTreeMap<String, Vec<String>>>,
    #[case] expected: Option<bool>,
) {
    let mut package = package(&[("tool", "bin")]);
    package.resolved_features = Some(Vec::new());
    package.dependency_features = dependencies;
    if let Some(target) = package.targets.first_mut() {
        target.required_features = vec!["lib_dep/extra".to_owned()];
    }

    assert_eq!(
        is_checked(&package, &CargoOptions::default()),
        expected,
        "a qualified requirement must follow the dependency's resolved features"
    );
}

/// A confirmed miss decides eligibility even beside an unreadable entry.
#[test]
fn a_confirmed_miss_outranks_an_unresolved_requirement() {
    let mut package = package(&[("tool", "bin")]);
    package.resolved_features = Some(Vec::new());
    package.dependency_features = None;
    if let Some(target) = package.targets.first_mut() {
        target.required_features = vec!["cli".to_owned(), "lib_dep/extra".to_owned()];
    }

    assert_eq!(
        is_checked(&package, &CargoOptions::default()),
        Some(false),
        "the missing own feature is enough to know Cargo skips the target"
    );
}

/// A build script alone is not `--all-targets` coverage.
///
/// Cargo always runs the build script for a package rather than selecting it,
/// so a package whose only enabled target is `build.rs` has no work under
/// `--all-targets` — its binary was excluded by `required-features`.
#[test]
fn a_lone_build_script_is_not_all_targets_coverage() {
    let mut package = package(&[("build-script-build", "custom-build"), ("tool", "bin")]);
    if let Some(target) = package.targets.get_mut(1) {
        target.required_features = vec!["cli".to_owned()];
    }
    package.resolved_features = Some(Vec::new());

    assert_eq!(
        is_checked(
            &package,
            &CargoOptions {
                all_targets: true,
                ..CargoOptions::default()
            }
        ),
        Some(false),
        "a build script must not stand in for the target Cargo skipped"
    );
}
