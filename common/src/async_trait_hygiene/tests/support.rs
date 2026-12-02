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
    AsyncTraitFamilyFacts,
    AsyncTraitFamilyIndex,
    ImplCounts,
    ImplInfo,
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
/// This re-derives every invariant from the recorded facts rather than
/// trusting the derivations, so a broken derivation fails the check.
pub(crate) fn assert_well_formed(index: &AsyncTraitFamilyIndex<u32, u32>) {
    assert_reads_back(index);
    assert_closure(index);
    assert_siblings(index);
    assert_counts_and_adapters(index);
}

/// Checks RI-6 and that every fact reads back through the accessors.
fn assert_reads_back(index: &AsyncTraitFamilyIndex<u32, u32>) {
    for key in index.dyn_required() {
        assert!(
            index.trait_info(key).is_some(),
            "dyn-required key {key} is not a recorded trait"
        );
    }
    for key in index.dyn_uses() {
        assert!(
            index.dyn_use_sites(key).next().is_some(),
            "dyn use set for {key} must be non-empty"
        );
    }
}

/// Checks RI-2 by running an independent fixpoint over the recorded facts.
fn assert_closure(index: &AsyncTraitFamilyIndex<u32, u32>) {
    let keys: Vec<u32> = index.traits().copied().collect();
    let position = |key: u32| keys.iter().position(|candidate| *candidate == key);
    let adjacency: Vec<Vec<usize>> = keys
        .iter()
        .map(|key| {
            index
                .supertraits_of(key)
                .copied()
                .filter_map(position)
                .collect::<Vec<usize>>()
        })
        .collect();
    let roots: Vec<usize> = index.dyn_uses().copied().filter_map(position).collect();
    let expected: BTreeSet<u32> = closure_oracle_fn(&adjacency, &roots)
        .into_iter()
        .enumerate()
        .filter_map(|(rank, reached)| reached.then(|| keys.get(rank).copied()).flatten())
        .collect();
    let actual: BTreeSet<u32> = index.dyn_required().copied().collect();
    assert_eq!(actual, expected, "RI-2: dyn_required is not the closure");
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
            (_, Some(SiblingMatch::Ambiguous(matched))) => {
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
