//! Property coverage of sibling derivation (P-SIBLING-ORACLE).
//!
//! The oracle is a direct set comprehension over the recorded names and
//! parents. Names are drawn from a small alphabet so collisions, and therefore
//! ambiguous matches and shared natives, are frequent.

use std::collections::{BTreeMap, BTreeSet};

use proptest::prelude::*;

use super::support::draw;
use crate::async_trait_hygiene::{
    AsyncTraitFamilyFacts,
    AsyncTraitFamilyIndex,
    FamilyNamingPolicy,
    SiblingMatch,
    TraitInfo,
};

/// Returns the trait name one drawn value denotes.
fn name_of(drawn: u32) -> &'static str {
    match drawn {
        0 => "Tool",
        1 => "NativeTool",
        2 => "NativeNativeTool",
        _ => "Other",
    }
}

/// Draws a fact set of distinct traits with names from a tiny alphabet.
fn draw_traits(seed: u64, count: u32) -> AsyncTraitFamilyFacts<u32, u32> {
    let mut state = seed | 1;
    let mut facts = AsyncTraitFamilyFacts::new();
    for key in 0..count {
        let name = name_of(draw(&mut state, 4));
        let parent = draw(&mut state, 2);
        facts.add_trait(
            key,
            TraitInfo::new(name, format!("crate::t{key}"), parent, false),
        );
    }
    facts
}

/// Recomputes the sibling candidates directly from the facts.
fn oracle(index: &AsyncTraitFamilyIndex<u32, u32>, key: u32) -> Option<SiblingMatch<u32>> {
    let policy = index.policy();
    let info = index.trait_info(&key)?;
    let expected = policy.native_name_for(info.name());
    let candidates: BTreeSet<u32> = index
        .traits()
        .copied()
        .filter(|candidate| *candidate != key)
        .filter(|candidate| {
            index.trait_info(candidate).is_some_and(|other| {
                other.name() == expected
                    && (policy.allows_cross_module_siblings() || other.parent() == info.parent())
            })
        })
        .collect();
    match candidates.len() {
        0 => None,
        1 => candidates.into_iter().next().map(SiblingMatch::Unique),
        _ => Some(SiblingMatch::Ambiguous(candidates)),
    }
}

proptest! {
    #[test]
    fn sibling_derivation_matches_the_oracle(seed in any::<u64>(), cross in any::<bool>()) {
        let facts = draw_traits(seed, 6);
        let policy = FamilyNamingPolicy::new("Native", cross);
        let index = facts.build_with(&policy).expect("well formed");
        let keys: Vec<u32> = index.traits().copied().collect();
        for key in keys {
            prop_assert_eq!(index.native_sibling_of(&key).cloned(), oracle(&index, key));
        }
        let mut expected_native_of: BTreeMap<u32, BTreeSet<u32>> = BTreeMap::new();
        for key in index.traits() {
            for candidate in index.native_sibling_of(key).into_iter().flat_map(SiblingMatch::candidates) {
                expected_native_of.entry(*candidate).or_default().insert(*key);
            }
        }
        for native in index.traits() {
            let recorded: BTreeSet<u32> = index.native_of(native).copied().collect();
            let expected = expected_native_of.get(native).cloned().unwrap_or_default();
            prop_assert_eq!(recorded, expected);
        }
    }
}
