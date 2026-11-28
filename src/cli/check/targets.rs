//! Target eligibility for the coverage listing.
//!
//! Cargo selects packages, then builds only the targets the target selectors
//! reach. A workspace member whose only target is a library contributes
//! nothing to `--bins`, so the listing must not claim Cargo will check it. The
//! rules below mirror Cargo's documented selection: the default is the library
//! and binary targets, `--all-targets` is everything, and every other selector
//! contributes the targets it names.
//!
//! A package whose facts carry no target information is kept: the listing
//! exists to expose coverage, and hiding a package on missing data would be the
//! worse error. Cargo remains the authority for the run itself.

use std::collections::BTreeSet;

use super::{cargo::CargoOptions, glob};
use crate::ports::{PackageFacts, TargetFacts};

/// Report whether the target selectors leave work for `package`.
///
/// A target whose `required_features` are not enabled is skipped by Cargo, so
/// it is skipped here too. Eligibility is decided over the enabled targets
/// only; the aggregate `--tests` and `--benches` selectors follow Cargo's
/// per-target harness flags rather than the target kind.
///
/// # Examples
///
/// ```
/// use whitaker::{
///     cli::check::{CargoOptions, targets::is_checked},
///     ports::{PackageFacts, TargetFacts},
/// };
///
/// let package = PackageFacts {
///     name: "app".to_owned(),
///     version: "0.1.0".to_owned(),
///     manifest_path: "/work/app/Cargo.toml".into(),
///     targets: vec![TargetFacts {
///         name: "app".to_owned(),
///         kinds: vec!["lib".to_owned()],
///         required_features: Vec::new(),
///         has_test_harness: true,
///     }],
///     features: Default::default(),
/// };
/// assert!(is_checked(&package, &CargoOptions::default()));
/// assert!(!is_checked(
///     &package,
///     &CargoOptions {
///         bins: true,
///         ..CargoOptions::default()
///     },
/// ));
/// ```
#[must_use]
pub fn is_checked(package: &PackageFacts, options: &CargoOptions) -> bool {
    if package.targets.is_empty() {
        return true;
    }
    let enabled: Vec<&TargetFacts> = package
        .targets
        .iter()
        .filter(|target| features_enabled(target, package, options))
        .collect();
    if options.all_targets {
        return !enabled.is_empty();
    }
    if any_selector(options) {
        return selector_matches(&enabled, options);
    }
    default_selected(&enabled)
}

/// Report whether the default selection (library and binary targets) has work.
fn default_selected(targets: &[&TargetFacts]) -> bool {
    targets
        .iter()
        .any(|target| target.is_library() || target.is_binary())
}

/// Report whether the caller's feature selection enables `target`.
fn features_enabled(target: &TargetFacts, package: &PackageFacts, options: &CargoOptions) -> bool {
    if target.required_features.is_empty() {
        return true;
    }
    let enabled = enabled_features(package, options);
    target
        .required_features
        .iter()
        .all(|required| enabled.contains(required))
}

/// Resolve the features this invocation enables for `package`.
///
/// `--all-features` enables every declared feature. Otherwise the `default`
/// feature is expanded unless `--no-default-features` was given, the features
/// the caller names are added, and every implied feature is followed.
fn enabled_features(package: &PackageFacts, options: &CargoOptions) -> BTreeSet<String> {
    if options.all_features {
        return package.features.keys().cloned().collect();
    }
    let mut pending: Vec<String> = Vec::new();
    if !options.no_default_features && package.features.contains_key("default") {
        pending.push("default".to_owned());
    }
    pending.extend(
        options
            .features
            .iter()
            .flat_map(|list| list.split([',', ' ']))
            .filter(|name| !name.is_empty())
            .filter_map(|name| explicit_feature(name, package).map(str::to_owned)),
    );
    let mut enabled = BTreeSet::new();
    while let Some(name) = pending.pop() {
        if !enabled.insert(name.clone()) {
            continue;
        }
        if let Some(implied) = package.features.get(&name) {
            pending.extend(implied.iter().cloned());
        }
    }
    enabled
}

/// Resolve a feature name the caller gave against this package.
///
/// Cargo accepts `package/feature` on the command line, so a feature of the
/// selected package is enabled by either its bare name or a qualifier naming
/// the package. A qualifier naming a dependency enables that dependency's
/// feature and cannot satisfy this package's own targets.
fn explicit_feature<'a>(name: &'a str, package: &PackageFacts) -> Option<&'a str> {
    match name.split_once('/') {
        Some((qualifier, feature)) => (qualifier == package.name).then_some(feature),
        None => Some(name),
    }
}

/// Report whether any target selector was given.
fn any_selector(options: &CargoOptions) -> bool {
    let flags = [
        options.lib,
        options.bins,
        options.tests,
        options.examples,
        options.benches,
    ];
    let name_lists = [
        &options.bin,
        &options.test,
        &options.example,
        &options.bench,
    ];

    flags.into_iter().any(|flag| flag) || name_lists.into_iter().any(|names| !names.is_empty())
}

/// Report whether `--lib` reaches the enabled targets.
fn library_selected(targets: &[&TargetFacts], options: &CargoOptions) -> bool {
    options.lib && targets.iter().any(|target| target.is_library())
}

/// Report whether an explicit selector reaches the enabled targets.
///
/// The aggregate flags and their named forms are listed together so the four
/// kinds differ only in their predicates and value lists. Cargo's `--tests`
/// builds the implicit test harness of a library or binary, while `--test NAME`
/// names an integration-test target, so the aggregate and named predicates
/// differ for that kind; the other kinds share one.
fn selector_matches(targets: &[&TargetFacts], options: &CargoOptions) -> bool {
    library_selected(targets, options)
        || [
            Selector::new(
                options.bins,
                TargetFacts::is_binary,
                TargetFacts::is_binary,
                &options.bin,
            ),
            Selector::new(
                options.tests,
                |target| target.has_test_harness,
                TargetFacts::is_test,
                &options.test,
            ),
            Selector::new(
                options.examples,
                TargetFacts::is_example,
                TargetFacts::is_example,
                &options.example,
            ),
            Selector::new(
                options.benches,
                |target| target.is_bench() || target.is_library() || target.is_binary(),
                TargetFacts::is_bench,
                &options.bench,
            ),
        ]
        .iter()
        .any(|selector| selected(targets, selector))
}

/// Combine an aggregate selector with the named selectors of the same kind.
///
/// Cargo's `--bins`, `--tests`, `--examples` and `--benches` select every
/// target the aggregate predicate reaches, while their named forms select one
/// target of the corresponding kind by pattern.
fn selected(targets: &[&TargetFacts], selector: &Selector<'_>) -> bool {
    let aggregate = selector.aggregate
        && targets
            .iter()
            .any(|target| (selector.aggregate_matches)(target));
    aggregate
        || selector
            .patterns
            .iter()
            .any(|pattern| named_target(targets, selector.named_matches, pattern))
}

/// One aggregate selector and its named forms.
struct Selector<'a> {
    /// Whether the aggregate flag was given.
    aggregate: bool,
    /// The targets the aggregate flag reaches.
    aggregate_matches: fn(&TargetFacts) -> bool,
    /// The kind a named selector must match.
    named_matches: fn(&TargetFacts) -> bool,
    /// The named selectors, as glob patterns.
    patterns: &'a [String],
}

impl<'a> Selector<'a> {
    /// Pair an aggregate flag with its predicates and named selectors.
    const fn new(
        aggregate: bool,
        aggregate_matches: fn(&TargetFacts) -> bool,
        named_matches: fn(&TargetFacts) -> bool,
        patterns: &'a [String],
    ) -> Self {
        Self {
            aggregate,
            aggregate_matches,
            named_matches,
            patterns,
        }
    }
}

/// Report whether a named selector matches an enabled target of the given kind.
fn named_target(
    targets: &[&TargetFacts],
    is_kind: fn(&TargetFacts) -> bool,
    pattern: &str,
) -> bool {
    targets
        .iter()
        .any(|target| is_kind(target) && glob::matches_name(pattern, &target.name))
}

#[cfg(test)]
#[path = "targets_tests.rs"]
mod tests;
