//! Check a discovered set of test targets against the installer convention.
//!
//! The checks are pure: they take the targets and the filter and return the
//! violations as messages. Keeping them free of filesystem access is what lets
//! the regression cases construct the exact mistakes a rename or split makes
//! without needing a fixture tree on disk.

use super::{
    discovery::TestTarget,
    markers::{Classification, FAST_MARKER, REQUIRED_DEFAULT_FILTER, SLOW_MARKER, SLOW_PREFIX},
};

/// Return why this target breaks the convention, if it does.
///
/// The declaration and the binary name must agree with what the default filter
/// does. A slow target must be excluded, so its name must carry the prefix; a
/// prefixed target must declare itself slow, so a later rename cannot drop the
/// declaration; and an undeclared target is refused because the classifier
/// cannot tell whether the default profile should run it.
fn classification_violation(target: &TestTarget) -> Option<String> {
    let name = target.name();
    let has_prefix = name.starts_with(SLOW_PREFIX);
    match (target.classification, has_prefix) {
        (Classification::Slow, false) => Some(format!(
            "`{name}` declares `{SLOW_MARKER}` but its binary name does not start with \
             `{SLOW_PREFIX}`, so the default filter would run it; rename the target to \
             `{SLOW_PREFIX}{name}`"
        )),
        (Classification::Fast, true) => Some(format!(
            "`{name}` declares `{FAST_MARKER}` but starts with `{SLOW_PREFIX}`, so the default \
             filter would skip a fast test; rename the target without the prefix"
        )),
        (Classification::Undeclared, _) => Some(format!(
            "`{name}` at `{}` declares neither `{SLOW_MARKER}` nor `{FAST_MARKER}`, so it is not \
             clear whether the default profile should exclude it; add `{FAST_MARKER}` for a fast \
             test, or the `{SLOW_PREFIX}` prefix and `{SLOW_MARKER}` for a slow one",
            target.relative_path
        )),
        (Classification::Slow, true) | (Classification::Fast, false) => None,
    }
}

/// Return every violation of the classification and prefix convention.
///
/// The filter must keep the anchored regex, because that is the clause that
/// makes the prefix exclusion effective. Each message names the offending
/// target so a failure is actionable without reading this module.
pub(crate) fn convention_violations(targets: &[TestTarget], filter: &str) -> Vec<String> {
    let mut violations = Vec::new();

    if filter != REQUIRED_DEFAULT_FILTER {
        violations.push(format!(
            "the default profile filter is {filter:?}; expected {REQUIRED_DEFAULT_FILTER:?} so \
             every `{SLOW_PREFIX}` binary is excluded and the Dylint examples stay excluded"
        ));
    }

    violations.extend(targets.iter().filter_map(classification_violation));
    violations
}

/// Return why the discovered set departs from the pinned inventory, if it does.
///
/// The pinned inventory is the other half of the safeguard: the declaration
/// check proves a target that exists is classified correctly, and this proves
/// the set of targets is the one the repository reviewed. A split adds a
/// target, a merge removes one, and a rename does both; each is named here.
pub(crate) fn precedence_violation(targets: &[TestTarget], expected: &[&str]) -> Option<String> {
    let discovered: Vec<&str> = targets.iter().map(TestTarget::name).collect();

    let added = names_missing_from(&discovered, expected);
    let removed = names_missing_from(expected, &discovered);
    if added.is_empty() && removed.is_empty() {
        return None;
    }

    Some(format!(
        "the installer test target set changed without updating EXPECTED_TEST_TARGETS: added \
         {added:?}; removed {removed:?}; update the inventory and the declaration in the same \
         change"
    ))
}

/// Return the names in `left` that `right` lacks, sorted.
fn names_missing_from(left: &[&str], right: &[&str]) -> Vec<String> {
    let mut missing: Vec<String> = left
        .iter()
        .filter(|name| !right.contains(name))
        .map(|name| (*name).to_owned())
        .collect();
    missing.sort_unstable();
    missing
}
