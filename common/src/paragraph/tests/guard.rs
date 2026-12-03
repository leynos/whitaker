//! Unit and property tests for guard sets.

use std::collections::BTreeSet;

use proptest::prelude::*;
use rstest::rstest;

use crate::paragraph::{GuardKind, GuardSet};

/// Generates any guard kind.
fn arb_guard_kind() -> impl Strategy<Value = GuardKind> {
    prop::sample::select(GuardKind::ALL.to_vec())
}

/// Generates any set of guard kinds.
fn arb_guard_kinds() -> impl Strategy<Value = BTreeSet<GuardKind>> {
    prop::collection::btree_set(arb_guard_kind(), 0..=GuardKind::ALL.len())
}

#[rstest]
#[case::empty(vec![], vec![])]
#[case::single(vec![GuardKind::Await], vec![GuardKind::Await])]
#[case::deduplicated(
    vec![GuardKind::Loop, GuardKind::Branch, GuardKind::Loop],
    vec![GuardKind::Branch, GuardKind::Loop],
)]
/// Verifies that it iterates members in declaration order.
fn iterates_members_in_declaration_order(
    #[case] kinds: Vec<GuardKind>,
    #[case] expected: Vec<GuardKind>,
) {
    let guards: GuardSet = kinds.into_iter().collect();

    assert_eq!(guards.iter().collect::<Vec<_>>(), expected);
}

/// Verifies that it reports empty only for the empty set.
#[rstest]
fn reports_empty_only_for_the_empty_set() {
    assert!(GuardSet::empty().is_empty());
    assert!(!GuardSet::empty().with(GuardKind::Branch).is_empty());
}

proptest! {
    /// `GuardSet` membership and iteration agree with a `BTreeSet` oracle.
    #[test]
    fn membership_agrees_with_the_set_model(kinds in arb_guard_kinds()) {
        let guards: GuardSet = kinds.iter().copied().collect();

        for kind in GuardKind::ALL {
            prop_assert_eq!(guards.contains(kind), kinds.contains(&kind));
        }
        prop_assert_eq!(guards.is_empty(), kinds.is_empty());
        prop_assert_eq!(guards.iter().collect::<BTreeSet<_>>(), kinds);
    }

    /// `union` agrees with the `BTreeSet` oracle.
    #[test]
    fn union_agrees_with_the_set_model(
        first in arb_guard_kinds(),
        second in arb_guard_kinds(),
    ) {
        let first_set: GuardSet = first.iter().copied().collect();
        let second_set: GuardSet = second.iter().copied().collect();
        let expected: BTreeSet<GuardKind> = first.union(&second).copied().collect();

        let union = first_set.union(second_set);
        prop_assert_eq!(union.iter().collect::<BTreeSet<_>>(), expected.clone());
        prop_assert_eq!(union.is_empty(), expected.is_empty());
    }

    /// `is_disjoint` agrees with the `BTreeSet` oracle.
    #[test]
    fn disjointness_agrees_with_the_set_model(
        first in arb_guard_kinds(),
        second in arb_guard_kinds(),
    ) {
        let first_set: GuardSet = first.iter().copied().collect();
        let second_set: GuardSet = second.iter().copied().collect();
        let expected = first.intersection(&second).next().is_none();

        prop_assert_eq!(first_set.is_disjoint(second_set), expected);
    }
}
