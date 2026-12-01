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
//! worse error. Cargo remains the authority for the run itself. A target whose
//! required features cannot be matched against Cargo's resolved feature set
//! leaves the package's answer unknown, and the listing is suppressed rather
//! than guessed.

use super::{cargo::CargoOptions, glob};
use crate::ports::{PackageFacts, TargetFacts};

/// Report whether the target selectors leave work for `package`.
///
/// A target whose `required_features` are not enabled is skipped by Cargo, so
/// it is skipped here too. Eligibility is decided over the enabled targets
/// only; the aggregate `--tests` and `--benches` selectors follow Cargo's
/// per-target harness flags rather than the target kind.
///
/// `None` means a target's requirements could not be matched against Cargo's
/// resolved feature set, so the caller must not claim the package is either
/// checked or skipped.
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
///     resolved_features: None,
///     dependency_features: None,
/// };
/// assert_eq!(
///     is_checked(&package, &CargoOptions::default()),
///     Some(true),
///     "a library is checked by default",
/// );
/// assert_eq!(
///     is_checked(
///         &package,
///         &CargoOptions {
///             bins: true,
///             ..CargoOptions::default()
///         },
///     ),
///     Some(false),
///     "`--bins` does not reach a library target",
/// );
/// ```
#[must_use]
pub fn is_checked(package: &PackageFacts, options: &CargoOptions) -> Option<bool> {
    if package.targets.is_empty() {
        return Some(true);
    }
    let mut unresolved = false;
    let enabled: Vec<&TargetFacts> = package
        .targets
        .iter()
        .filter(|target| {
            features_enabled(target, package).unwrap_or_else(|| {
                unresolved = true;
                false
            })
        })
        .collect();
    let selected = if options.all_targets {
        // Cargo's `--all-targets` means library, binary, test, benchmark and
        // example targets. A `custom-build` target is the build script, which
        // Cargo always runs for the package rather than selecting it, so a
        // package whose only enabled target is `build.rs` has no work here.
        enabled
            .iter()
            .any(|target| !target.kinds.iter().any(|kind| kind == "custom-build"))
    } else if any_selector(options) {
        selector_matches(&enabled, options)
    } else {
        default_selected(&enabled)
    };
    if selected {
        Some(true)
    } else if unresolved {
        // A target whose features the model cannot establish may have been
        // the one the selector reached, so the package's answer is unknown.
        None
    } else {
        Some(false)
    }
}

/// Report whether the default selection (library and binary targets) has work.
fn default_selected(targets: &[&TargetFacts]) -> bool {
    targets
        .iter()
        .any(|target| target.is_library() || target.is_binary())
}

/// Report whether Cargo's resolved features satisfy `target`'s requirements.
///
/// Every entry must be enabled; one confirmed miss is enough to know Cargo
/// skips the target, while an unreadable entry leaves the answer unknown only
/// when nothing else already decided it.
fn features_enabled(target: &TargetFacts, package: &PackageFacts) -> Option<bool> {
    let mut unresolved = false;
    for required in &target.required_features {
        match required_feature_enabled(required, package) {
            Some(true) => {}
            Some(false) => return Some(false),
            None => unresolved = true,
        }
    }
    if unresolved { None } else { Some(true) }
}

/// Report whether one `required-features` entry is enabled.
///
/// A plain entry names one of the package's own features. A qualified entry,
/// such as `lib_dep/extra`, names a dependency's feature; Cargo enables it
/// through any dependency edge that activates it, so the dependency's own
/// resolved set answers the question. A qualifier the resolve data does not
/// report names a dependency Cargo did not activate (or an unknown one), and
/// Cargo then treats the target as ineligible — it warns and skips it.
fn required_feature_enabled(required: &str, package: &PackageFacts) -> Option<bool> {
    let Some((qualifier, feature)) = required.split_once('/') else {
        return package
            .resolved_features
            .as_ref()
            .map(|enabled| enabled.iter().any(|name| name == required));
    };
    let dependencies = package.dependency_features.as_ref()?;
    Some(
        dependencies
            .get(qualifier)
            .is_some_and(|enabled| enabled.iter().any(|name| name == feature)),
    )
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
