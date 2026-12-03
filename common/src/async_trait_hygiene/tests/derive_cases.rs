//! Named sibling and adapter derivation cases (T-SIBLINGS and T-ADAPTERS).

use std::collections::BTreeSet;

use rstest::rstest;

use crate::async_trait_hygiene::{
    AsyncTraitFamilyFacts,
    FamilyAnomaly,
    FamilyNamingPolicy,
    ImplInfo,
    SelfTyKind,
    SiblingMatch,
    TraitInfo,
};

/// Builds a fact set with two traits at the given parents.
fn two_traits(parent_a: u32, parent_b: u32) -> AsyncTraitFamilyFacts<u32, u32> {
    let mut facts: AsyncTraitFamilyFacts<u32, u32> = AsyncTraitFamilyFacts::new();
    facts.add_trait(1, TraitInfo::new("Tool", "crate::Tool", parent_a, false));
    facts.add_trait(
        2,
        TraitInfo::new("NativeTool", "crate::NativeTool", parent_b, false),
    );
    facts
}

#[rstest]
fn same_parent_matches() {
    let index = two_traits(7, 7).build().expect("well formed");
    assert_eq!(index.native_sibling_of(&1), Some(&SiblingMatch::Unique(2)));
    assert_eq!(index.native_of(&2).copied().collect::<Vec<_>>(), vec![1]);
}

#[rstest]
fn different_parent_does_not_match_by_default() {
    let index = two_traits(7, 8).build().expect("well formed");
    assert!(index.native_sibling_of(&1).is_none());
    assert_eq!(index.native_of(&2).count(), 0);
}

#[rstest]
fn different_parent_matches_with_cross_module_policy() {
    let policy = FamilyNamingPolicy::new("Native", true);
    let index = two_traits(7, 8).build_with(&policy).expect("well formed");
    assert_eq!(index.native_sibling_of(&1), Some(&SiblingMatch::Unique(2)));
    assert_eq!(index.policy(), &policy);
}

#[rstest]
fn two_candidates_are_ambiguous_and_recorded() {
    let mut facts = two_traits(7, 7);
    facts.add_trait(
        3,
        TraitInfo::new("NativeTool", "crate::legacy::NativeTool", 9, false),
    );
    let policy = FamilyNamingPolicy::new("Native", true);
    let index = facts.build_with(&policy).expect("well formed");
    let expected = SiblingMatch::Ambiguous(BTreeSet::from([2, 3]));
    assert_eq!(index.native_sibling_of(&1), Some(&expected));
    let anomalies: BTreeSet<FamilyAnomaly<u32>> = index.anomalies().cloned().collect();
    assert_eq!(
        anomalies,
        BTreeSet::from([FamilyAnomaly::AmbiguousNativeSibling {
            dyn_trait: 1,
            candidates: BTreeSet::from([2, 3]),
        }])
    );
}

#[rstest]
fn prefix_plus_own_name_is_not_its_own_sibling() {
    let mut facts: AsyncTraitFamilyFacts<u32, u32> = AsyncTraitFamilyFacts::new();
    facts.add_trait(1, TraitInfo::new("Tool", "crate::Tool", 7, false));
    // With an empty prefix the expected sibling name is the trait's own name,
    // so the only candidate is the trait itself and self-exclusion decides it.
    let self_named = FamilyNamingPolicy::new("", false);
    let lone_trait = facts.clone().build_with(&self_named).expect("well formed");
    assert!(lone_trait.native_sibling_of(&1).is_none());
    facts.add_trait(
        2,
        TraitInfo::new("NativeTool", "crate::NativeTool", 7, false),
    );
    let index = facts.build().expect("well formed");
    assert_eq!(index.native_sibling_of(&1), Some(&SiblingMatch::Unique(2)));
    assert!(index.native_sibling_of(&2).is_none());
}

#[rstest]
fn one_native_trait_serving_two_dyn_traits_is_recorded() {
    let mut facts: AsyncTraitFamilyFacts<u32, u32> = AsyncTraitFamilyFacts::new();
    facts.add_trait(1, TraitInfo::new("Tool", "crate::a::Tool", 7, false));
    facts.add_trait(2, TraitInfo::new("Tool", "crate::b::Tool", 7, false));
    facts.add_trait(
        3,
        TraitInfo::new("NativeTool", "crate::NativeTool", 8, false),
    );
    let policy = FamilyNamingPolicy::new("Native", true);
    let index = facts.build_with(&policy).expect("well formed");
    assert_eq!(index.native_of(&3).copied().collect::<Vec<_>>(), vec![1, 2]);
    assert!(index.anomalies().any(|anomaly| matches!(
        anomaly,
        FamilyAnomaly::NativeSiblingSharedByMany {
            native_trait: 3,
            ..
        }
    )));
}

#[rstest]
fn custom_prefix_works() {
    let mut facts: AsyncTraitFamilyFacts<u32, u32> = AsyncTraitFamilyFacts::new();
    facts.add_trait(1, TraitInfo::new("Tool", "crate::Tool", 7, false));
    facts.add_trait(2, TraitInfo::new("AsyncTool", "crate::AsyncTool", 7, false));
    let policy = FamilyNamingPolicy::new("Async", false);
    let index = facts.build_with(&policy).expect("well formed");
    assert_eq!(index.native_sibling_of(&1), Some(&SiblingMatch::Unique(2)));
}

/// Builds a family with one impl of trait 1 whose self type is `self_ty`.
fn family_with_impl(self_ty: SelfTyKind<u32>) -> AsyncTraitFamilyFacts<u32, u32> {
    let mut facts = two_traits(7, 7);
    facts.add_impl(5, ImplInfo::new(1, self_ty, "crate::impls", false));
    facts
}

#[rstest]
fn ambiguous_sibling_yields_no_adapter_but_the_impl_is_counted() {
    let mut facts: AsyncTraitFamilyFacts<u32, u32> = AsyncTraitFamilyFacts::new();
    facts.add_trait(1, TraitInfo::new("Tool", "crate::Tool", 7, false));
    facts.add_trait(
        2,
        TraitInfo::new("NativeTool", "crate::NativeTool", 7, false),
    );
    facts.add_trait(
        3,
        TraitInfo::new("NativeTool", "crate::legacy::NativeTool", 9, false),
    );
    facts.add_impl(
        5,
        ImplInfo::new(
            1,
            SelfTyKind::TypeParam {
                bounds: BTreeSet::from([2]),
            },
            "crate::impls",
            false,
        ),
    );
    let policy = FamilyNamingPolicy::new("Native", true);
    let index = facts.build_with(&policy).expect("well formed");
    assert!(matches!(
        index.native_sibling_of(&1),
        Some(SiblingMatch::Ambiguous(_))
    ));
    assert_eq!(index.adapters_of(&1).count(), 0);
    assert_eq!(index.impl_counts(&1).type_param(), 1);
}

#[rstest]
fn type_parameter_bounded_by_the_sibling_is_an_adapter() {
    let facts = family_with_impl(SelfTyKind::TypeParam {
        bounds: BTreeSet::from([2]),
    });
    let index = facts.build().expect("well formed");
    assert_eq!(index.adapters_of(&1).copied().collect::<Vec<_>>(), vec![5]);
    assert_eq!(index.impl_counts(&1).type_param(), 1);
}

#[rstest]
fn type_parameter_bounded_by_another_trait_is_not_an_adapter() {
    let facts = family_with_impl(SelfTyKind::TypeParam {
        bounds: BTreeSet::from([1]),
    });
    let index = facts.build().expect("well formed");
    assert_eq!(index.adapters_of(&1).count(), 0);
    assert_eq!(index.impl_counts(&1).total(), 1);
}

#[rstest]
fn concrete_impl_is_not_an_adapter() {
    let facts = family_with_impl(SelfTyKind::Concrete {
        path: "crate::StdioTransport".to_owned(),
    });
    let index = facts.build().expect("well formed");
    assert_eq!(index.adapters_of(&1).count(), 0);
    assert_eq!(index.impl_counts(&1).concrete(), 1);
}

#[rstest]
fn absent_sibling_means_no_adapter_but_the_impl_is_counted() {
    let mut facts: AsyncTraitFamilyFacts<u32, u32> = AsyncTraitFamilyFacts::new();
    facts.add_trait(1, TraitInfo::new("Tool", "crate::Tool", 7, false));
    facts.add_impl(
        5,
        ImplInfo::new(
            1,
            SelfTyKind::TypeParam {
                bounds: BTreeSet::from([2]),
            },
            "crate::impls",
            false,
        ),
    );
    facts.add_trait(
        2,
        TraitInfo::new("NativeTool", "crate::NativeTool", 8, false),
    );
    let index = facts.build().expect("well formed");
    assert!(index.native_sibling_of(&1).is_none());
    assert_eq!(index.adapters_of(&1).count(), 0);
    assert_eq!(index.impl_counts(&1).type_param(), 1);
}
