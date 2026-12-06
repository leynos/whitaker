//! Fixtures, independent oracles, and well-formedness checks.
//!
//! The oracles here are written independently of the production code. The
//! closure oracle is a set fixpoint that repeatedly adds successors until
//! nothing changes, which is a different algorithm from the worklist kernel.
//! `assert_well_formed` re-derives the representation invariants without
//! calling the derivations it checks.

use std::collections::{BTreeMap, BTreeSet};

use rstest::fixture;

use crate::async_trait_hygiene::{
    AliasRef,
    AsyncTraitFamilyFacts,
    AsyncTraitFamilyIndex,
    ImplCounts,
    ImplInfo,
    ReturnShape,
    SelfTyKind,
    SiblingMatch,
    TraitInfo,
};

/// Draws a value below `bound` from a rolling state, without division.
pub(crate) fn draw(state: &mut u64, bound: u32) -> u32 {
    *state = state
        .wrapping_mul(6_364_136_223_846_793_005)
        .wrapping_add(1);
    let uniform = u32::try_from(*state >> 32).expect("the top 32 bits fit in u32");
    u32::try_from((u128::from(uniform) * u128::from(bound)) >> 32)
        .expect("a reduced draw fits in u32")
}

/// Computes reachability as a set fixpoint, independent of the kernel.
///
/// Roots and successors outside the graph are ignored, matching the kernel's
/// documented tolerance.
pub(crate) fn closure_oracle_fn(adjacency: &[Vec<usize>], roots: &[usize]) -> Vec<bool> {
    let in_range = |node: &usize| *node < adjacency.len();
    let mut reached: BTreeSet<usize> = roots.iter().copied().filter(in_range).collect();
    loop {
        let mut next = reached.clone();
        for node in &reached {
            if let Some(successors) = adjacency.get(*node) {
                next.extend(successors.iter().copied().filter(in_range));
            }
        }
        if next == reached {
            break;
        }
        reached = next;
    }
    (0..adjacency.len())
        .map(|node| reached.contains(&node))
        .collect()
}

/// Builds a two-trait family whose dyn trait inherits the other as supertrait.
#[fixture]
pub(crate) fn database_family() -> AsyncTraitFamilyFacts<u32, u32> {
    let mut facts = AsyncTraitFamilyFacts::new();
    facts.add_trait(
        1,
        TraitInfo::new("Database", "crate::db::Database", 10, false),
    );
    facts.add_trait(
        2,
        TraitInfo::new(
            "ConversationStore",
            "crate::db::ConversationStore",
            10,
            false,
        ),
    );
    facts.add_supertrait(1, 2);
    facts.add_dyn_use(1, 1);
    facts
}

/// Adds a trait, its native sibling, and a blanket adapter to `facts`.
pub(crate) fn add_native_family(facts: &mut AsyncTraitFamilyFacts<u32, u32>) {
    facts.add_trait(1, TraitInfo::new("Tool", "crate::Tool", 5, false));
    facts.add_trait(
        2,
        TraitInfo::new("NativeTool", "crate::NativeTool", 5, false),
    );
    facts.add_impl(
        3,
        ImplInfo::new(
            1,
            SelfTyKind::TypeParam {
                bounds: BTreeSet::from([2]),
            },
            "crate::adapter",
            false,
        ),
    );
    facts.add_impl(
        4,
        ImplInfo::new(
            1,
            SelfTyKind::Concrete {
                path: "crate::Shaper".to_owned(),
            },
            "crate::impls",
            false,
        ),
    );
}

/// Checks the representation invariants an index must satisfy.
///
/// Every check re-derives its invariant from the recorded facts rather than
/// trusting the derivation under test, and the closure check is a fixpoint
/// over trait keys, not over the kernel's dense indices.
pub(crate) fn assert_well_formed(index: &AsyncTraitFamilyIndex<u32, u32>) {
    assert_keys_disjoint(index);
    assert_references_resolve(index);
    assert_closure_over_keys(index);
    assert_siblings(index);
    assert_counts_and_adapters(index);
}

/// Checks RI-0 and RI-6 from the recorded facts.
fn assert_keys_disjoint(index: &AsyncTraitFamilyIndex<u32, u32>) {
    let traits: BTreeSet<u32> = index.traits().copied().collect();
    let impls: BTreeSet<u32> = index.impls().copied().collect();
    let methods: BTreeSet<u32> = index
        .traits()
        .flat_map(|key| index.methods_of(key).map(|(method, _)| *method))
        .collect();
    assert!(
        traits.is_disjoint(&impls),
        "RI-0: a trait key is an impl key"
    );
    assert!(
        traits.is_disjoint(&methods),
        "RI-0: a trait key is a method key"
    );
    assert!(
        impls.is_disjoint(&methods),
        "RI-0: an impl key is a method key"
    );
    let aliases: BTreeSet<u32> = index.boxed_future_aliases().map(|(key, _)| *key).collect();
    assert!(
        traits.is_disjoint(&aliases),
        "RI-0: a trait key is an alias key"
    );
    assert!(
        impls.is_disjoint(&aliases),
        "RI-0: an impl key is an alias key"
    );
    assert!(
        methods.is_disjoint(&aliases),
        "RI-0: a method key is an alias key"
    );
    for key in index.dyn_uses() {
        assert!(
            index.dyn_use_sites(key).next().is_some(),
            "RI-6: the dyn use set for {key} is empty"
        );
    }
}

/// Checks RI-1 by resolving every reference through the accessors.
fn assert_references_resolve(index: &AsyncTraitFamilyIndex<u32, u32>) {
    assert_dyn_use_references(index);
    assert_supertrait_references(index);
    assert_impl_references(index);
    assert_alias_references(index);
}

/// Checks that every dyn use names a recorded trait.
fn assert_dyn_use_references(index: &AsyncTraitFamilyIndex<u32, u32>) {
    for key in index.dyn_uses() {
        assert!(
            index.trait_info(key).is_some(),
            "RI-1: dyn use {key} is not a recorded trait"
        );
    }
}

/// Checks that every supertrait end names a recorded trait.
fn assert_supertrait_references(index: &AsyncTraitFamilyIndex<u32, u32>) {
    for key in index.supertrait_owners() {
        assert!(
            index.trait_info(key).is_some(),
            "RI-1: supertraits are declared by an unrecorded trait"
        );
        for parent in index.supertraits_of(key) {
            assert!(
                index.trait_info(parent).is_some(),
                "RI-1: supertrait {parent} of {key} is not recorded"
            );
        }
    }
}

/// Checks that every impl names a recorded trait and recorded bounds.
fn assert_impl_references(index: &AsyncTraitFamilyIndex<u32, u32>) {
    for key in index.impls() {
        let info = index
            .impl_info(key)
            .expect("RI-1: a listed impl has metadata");
        assert!(
            index.trait_info(info.trait_key()).is_some(),
            "RI-1: impl {key} names an unrecorded trait"
        );
        for bound in info.self_ty().type_param_bounds().into_iter().flatten() {
            assert!(
                index.trait_info(bound).is_some(),
                "RI-1: impl {key} is bounded by an unrecorded trait"
            );
        }
    }
}

/// Checks that every local alias reference names a recorded alias.
fn assert_alias_references(index: &AsyncTraitFamilyIndex<u32, u32>) {
    for key in index.traits() {
        for (_, shape) in index.methods_of(key) {
            if let ReturnShape::BoxedFutureAlias {
                alias: AliasRef::Local(alias_key),
                ..
            } = shape.return_shape()
            {
                assert!(
                    index.boxed_future_alias(alias_key).is_some(),
                    "RI-1: a method of {key} names an unrecorded alias"
                );
            }
        }
    }
}

/// Checks RI-2 as a fixpoint over trait keys.
fn assert_closure_over_keys(index: &AsyncTraitFamilyIndex<u32, u32>) {
    let mut reached: BTreeSet<u32> = index.dyn_uses().copied().collect();
    loop {
        let mut next = reached.clone();
        for key in &reached {
            next.extend(index.supertraits_of(key).copied());
        }
        if next == reached {
            break;
        }
        reached = next;
    }
    let recorded: BTreeSet<u32> = index.dyn_required().copied().collect();
    assert_eq!(
        recorded, reached,
        "RI-2: dyn_required is not the closure over trait keys"
    );
}

/// Checks RI-4 by recomputing sibling candidates directly from the facts.
fn assert_siblings(index: &AsyncTraitFamilyIndex<u32, u32>) {
    let policy = index.policy();
    let mut by_name: BTreeMap<String, BTreeSet<u32>> = BTreeMap::new();
    for key in index.traits() {
        if let Some(info) = index.trait_info(key) {
            by_name
                .entry(info.name().to_owned())
                .or_default()
                .insert(*key);
        }
    }
    for key in index.traits() {
        let Some(info) = index.trait_info(key) else {
            continue;
        };
        let expected = by_name.get(&policy.native_name_for(info.name()));
        let candidates: BTreeSet<u32> = expected
            .into_iter()
            .flatten()
            .copied()
            .filter(|candidate| candidate != key)
            .filter(|candidate| {
                policy.allows_cross_module_siblings()
                    || index
                        .trait_info(candidate)
                        .is_some_and(|other| other.parent() == info.parent())
            })
            .collect();
        let actual = index.native_sibling_of(key);
        match (candidates.len(), actual) {
            (0, None) => {}
            (1, Some(SiblingMatch::Unique(matched))) => {
                assert_eq!(candidates.first(), Some(matched), "RI-4: sibling differs");
            }
            (count, Some(SiblingMatch::Ambiguous(matched))) if count >= 2 => {
                assert_eq!(matched, &candidates, "RI-4: ambiguous set differs");
            }
            (count, other) => panic!("RI-4: {count} candidates but {other:?} recorded"),
        }
    }
}

/// Checks RI-3 and RI-5 against direct counts.
fn assert_counts_and_adapters(index: &AsyncTraitFamilyIndex<u32, u32>) {
    let mut expected: BTreeMap<u32, ImplCounts> = BTreeMap::new();
    let mut impls_by_trait: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
    for impl_key in index.impls() {
        let Some(info) = index.impl_info(impl_key) else {
            continue;
        };
        impls_by_trait
            .entry(*info.trait_key())
            .or_default()
            .push(*impl_key);
        let counts = expected.entry(*info.trait_key()).or_default();
        let (mut type_param, mut concrete, mut other) =
            (counts.type_param(), counts.concrete(), counts.other());
        match info.self_ty() {
            SelfTyKind::TypeParam { .. } => type_param += 1,
            SelfTyKind::Concrete { .. } => concrete += 1,
            SelfTyKind::Other => other += 1,
        }
        *counts = ImplCounts::new(type_param, concrete, other);
    }
    for key in index.traits() {
        let recorded = index.impl_counts(key);
        let wanted = expected.get(key).copied().unwrap_or_default();
        assert_eq!(recorded, wanted, "RI-3: impl counts differ for {key}");
    }
    for key in index.traits() {
        let adapters: Vec<u32> = index.adapters_of(key).copied().collect();
        let sibling = index
            .native_sibling_of(key)
            .and_then(SiblingMatch::unique)
            .copied();
        let wanted: Vec<u32> = impls_by_trait
            .get(key)
            .into_iter()
            .flatten()
            .copied()
            .filter(|impl_key| {
                index.impl_info(impl_key).is_some_and(|info| {
                    sibling.is_some_and(|native| info.self_ty().is_type_param_bounded_by(&native))
                })
            })
            .collect();
        assert_eq!(adapters, wanted, "RI-5: adapters differ for {key}");
    }
}
