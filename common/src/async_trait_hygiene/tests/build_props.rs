//! Property coverage of the builder: fidelity, defect rejection, and order.
//!
//! P-FAITHFUL: every supplied fact reads back through the accessors.
//! P-WELLFORMED: injecting exactly one defect yields the matching error.
//! P-ORDER: any permutation of the same fact sequence builds an equal index.

use std::collections::BTreeSet;

use proptest::prelude::*;

use super::{
    build_readback::assert_faithful,
    support::{assert_well_formed, draw},
};
use crate::async_trait_hygiene::{
    AliasRef,
    AsyncMethodShape,
    AsyncTraitFamilyFacts,
    AsyncTraitFamilyIndex,
    BoxedFutureAliasInfo,
    FactKind,
    FamilyIndexError,
    ImplInfo,
    LifetimeBound,
    MethodDispatch,
    MethodKey,
    ReturnShape,
    SelfTyKind,
    SendBound,
    TraitInfo,
};

/// One recorded fact, so a sequence of them can be permuted freely.
#[derive(Clone, Debug)]
pub(crate) enum Fact {
    Trait(u32, &'static str, u32),
    ExpandedTrait(u32, &'static str, u32),
    DynUse(u32, u32),
    Supertrait(u32, u32),
    Alias(u32),
    Method(u32, u32),
    MethodLocal(u32, u32, u32),
    Impl(u32, u32, u32),
    ExpandedImpl(u32, u32, u32),
}

/// Returns the dispatch the generator records for a foreign-alias method.
pub(crate) fn foreign_dispatch() -> MethodDispatch { MethodDispatch::new(true, 1, false) }

/// Returns the dispatch the generator records for a local-alias method.
pub(crate) fn local_dispatch() -> MethodDispatch { MethodDispatch::new(false, 2, true) }

/// Returns the return shape the generator records for a foreign-alias method.
pub(crate) fn foreign_alias_shape() -> ReturnShape<u32> {
    ReturnShape::BoxedFutureAlias {
        alias: AliasRef::Foreign {
            def_path: "futures::future::BoxFuture".to_owned(),
        },
        send: SendBound::Send,
        lifetime: LifetimeBound::Absent,
    }
}

/// Returns the return shape the generator records for a local-alias method.
pub(crate) fn local_alias_shape(alias_key: u32) -> ReturnShape<u32> {
    ReturnShape::BoxedFutureAlias {
        alias: AliasRef::Local(alias_key),
        send: SendBound::Send,
        lifetime: LifetimeBound::Absent,
    }
}

/// Builds an index from a fact sequence in the order given.
fn build_from(facts: &[Fact]) -> Result<AsyncTraitFamilyIndex<u32, u32>, FamilyIndexError<u32>> {
    let mut builder: AsyncTraitFamilyFacts<u32, u32> = AsyncTraitFamilyFacts::new();
    for fact in facts {
        match fact {
            Fact::Trait(key, name, parent) => {
                builder.add_trait(
                    *key,
                    TraitInfo::new(*name, format!("crate::{name}"), *parent, false),
                );
            }
            Fact::ExpandedTrait(key, name, parent) => {
                builder.add_trait(
                    *key,
                    TraitInfo::new(*name, format!("crate::{name}"), *parent, true),
                );
            }
            Fact::DynUse(key, site) => builder.add_dyn_use(*key, *site),
            Fact::Supertrait(from, to) => builder.add_supertrait(*from, *to),
            Fact::Alias(key) => builder.add_boxed_future_alias(
                *key,
                BoxedFutureAliasInfo::new("BoxFuture", "crate::BoxFuture", SendBound::Send, true),
            ),
            Fact::Method(trait_key, method_key) => builder.add_method_shape(
                MethodKey::new(*trait_key, *method_key),
                AsyncMethodShape::new(
                    "run",
                    foreign_alias_shape(),
                    *method_key,
                    foreign_dispatch(),
                ),
            ),
            Fact::MethodLocal(trait_key, method_key, alias_key) => builder.add_method_shape(
                MethodKey::new(*trait_key, *method_key),
                AsyncMethodShape::new(
                    "run",
                    local_alias_shape(*alias_key),
                    *method_key,
                    local_dispatch(),
                ),
            ),
            Fact::Impl(key, trait_key, bound) => {
                builder.add_impl(
                    *key,
                    ImplInfo::new(
                        *trait_key,
                        SelfTyKind::TypeParam {
                            bounds: BTreeSet::from([*bound]),
                        },
                        "crate::impls",
                        false,
                    ),
                );
            }
            Fact::ExpandedImpl(key, trait_key, bound) => {
                builder.add_impl(
                    *key,
                    ImplInfo::new(
                        *trait_key,
                        SelfTyKind::TypeParam {
                            bounds: BTreeSet::from([*bound]),
                        },
                        "crate::impls",
                        true,
                    ),
                );
            }
        }
    }
    builder.build()
}

/// Draws a coherent fact sequence from a seed.
fn draw_facts(seed: u64) -> Vec<Fact> {
    let mut state = seed | 1;
    let mut facts = vec![
        Fact::Trait(0, "Tool", 0),
        Fact::Trait(1, "NativeTool", 0),
        Fact::Trait(2, "NativeNativeTool", 0),
        Fact::ExpandedTrait(3, "NativeTool", 1),
    ];
    for _ in 0..draw(&mut state, 4) {
        facts.push(Fact::DynUse(draw(&mut state, 3), draw(&mut state, 8)));
    }
    for _ in 0..draw(&mut state, 4) {
        facts.push(Fact::Supertrait(draw(&mut state, 3), draw(&mut state, 3)));
    }
    facts.push(Fact::Alias(10));
    facts.push(Fact::Method(draw(&mut state, 3), 11 + draw(&mut state, 5)));
    // A valid local-alias method, so the local shape is read back and not
    // only rejected in the defect cases.
    facts.push(Fact::MethodLocal(
        draw(&mut state, 3),
        30 + draw(&mut state, 5),
        10,
    ));
    for slot in 0..draw(&mut state, 5) {
        let trait_key = draw(&mut state, 3);
        let bound = draw(&mut state, 4);
        // Vary the expansion flag so read-back cannot pass on a constant.
        let fact = if slot == 0 {
            Fact::ExpandedImpl(20 + slot, trait_key, bound)
        } else {
            Fact::Impl(20 + slot, trait_key, bound)
        };
        facts.push(fact);
    }
    facts
}

proptest! {
    #[test]
    fn every_fact_reads_back_and_the_index_is_well_formed(seed in any::<u64>()) {
        let facts = draw_facts(seed);
        let index = build_from(&facts).expect("a coherent fact set");
        assert_faithful(&facts, &index);
        assert_well_formed(&index);
    }

    #[test]
    fn permuting_the_fact_sequence_changes_nothing(seed in any::<u64>(), shuffle in any::<u64>()) {
        let facts = draw_facts(seed);
        let mut permuted = facts.clone();
        let mut state = shuffle | 1;
        for slot in (1..permuted.len()).rev() {
            let bound = u32::try_from(slot + 1).expect("a small permutation");
            let swap = usize::try_from(draw(&mut state, bound)).expect("a small index");
            permuted.swap(slot, swap);
        }
        prop_assert!(permuted.len() >= 2);
        prop_assert_eq!(build_from(&facts), build_from(&permuted));
    }
}

/// Returns a copy of `facts` with one extra fact appended.
fn with_extra(facts: &[Fact], extra: Fact) -> Vec<Fact> {
    let mut extended = facts.to_vec();
    extended.push(extra);
    extended
}

/// Builds the error a dangling alias reference reports.
fn unknown_alias(key: u32) -> FamilyIndexError<u32> {
    FamilyIndexError::UnknownKey {
        key,
        expected: FactKind::Alias,
        referenced_by: FactKind::ReturnAlias,
    }
}

/// Builds the error a dangling trait reference reports.
fn unknown(key: u32, referenced_by: FactKind) -> FamilyIndexError<u32> {
    FamilyIndexError::UnknownKey {
        key,
        expected: FactKind::Trait,
        referenced_by,
    }
}

proptest! {
    #[test]
    fn every_single_defect_is_rejected(seed in any::<u64>()) {
        let facts = draw_facts(seed);
        let cases = [
            (with_extra(&facts, Fact::Supertrait(0, 99)), unknown(99, FactKind::Supertrait)),
            (with_extra(&facts, Fact::DynUse(98, 0)), unknown(98, FactKind::DynUse)),
            (with_extra(&facts, Fact::Impl(60, 97, 0)), unknown(97, FactKind::Impl)),
            (with_extra(&facts, Fact::Impl(61, 0, 96)), unknown(96, FactKind::ImplBound)),
            (with_extra(&facts, Fact::MethodLocal(0, 70, 95)), unknown_alias(95)),
            (
                with_extra(&facts, Fact::Trait(0, "Tool", 0)),
                FamilyIndexError::DuplicateKey { key: 0, first: FactKind::Trait, second: FactKind::Trait },
            ),
            (
                with_extra(&facts, Fact::Impl(0, 0, 0)),
                FamilyIndexError::DuplicateKey { key: 0, first: FactKind::Trait, second: FactKind::Impl },
            ),
        ];
        for (injected, expected) in cases {
            prop_assert_eq!(build_from(&injected), Err(expected));
        }
    }

    /// Order independence holds for malformed sequences as well.
    #[test]
    fn malformed_sequences_are_order_independent(seed in any::<u64>(), shuffle in any::<u64>()) {
        let mut facts = draw_facts(seed);
        facts.push(Fact::Supertrait(0, 9));
        facts.push(Fact::DynUse(8, 0));
        // A conflicting duplicate: an overwrite would change the trait's name
        // and parent, so the error must not depend on which copy came first.
        facts.push(Fact::Trait(0, "OtherTool", 5));
        let mut permuted = facts.clone();
        let mut state = shuffle | 1;
        for slot in (1..permuted.len()).rev() {
            let bound = u32::try_from(slot + 1).expect("a small permutation");
            let swap = usize::try_from(draw(&mut state, bound)).expect("a small index");
            permuted.swap(slot, swap);
        }
        prop_assert!(permuted.len() >= 2);
        prop_assert!(build_from(&facts).is_err());
        prop_assert_eq!(build_from(&facts), build_from(&permuted));
    }

    /// A conflicting duplicate alone reports the same error in both orders.
    #[test]
    fn conflicting_duplicate_is_order_independent(seed in any::<u64>()) {
        let facts = draw_facts(seed);
        let forward = with_extra(&with_extra(&facts, Fact::Trait(0, "Tool", 0)), Fact::Trait(0, "OtherTool", 5));
        let backward = with_extra(&with_extra(&facts, Fact::Trait(0, "OtherTool", 5)), Fact::Trait(0, "Tool", 0));
        prop_assert_eq!(
            build_from(&forward),
            Err(FamilyIndexError::DuplicateKey {
                key: 0,
                first: FactKind::Trait,
                second: FactKind::Trait,
            })
        );
        prop_assert_eq!(build_from(&forward), build_from(&backward));
    }

    /// With two defects the least key wins, whatever order they arrived in.
    #[test]
    fn the_least_missing_key_wins_whatever_the_order(seed in any::<u64>()) {
        let facts = draw_facts(seed);
        let forward = with_extra(&with_extra(&facts, Fact::Supertrait(0, 9)), Fact::DynUse(8, 0));
        let backward = with_extra(&with_extra(&facts, Fact::DynUse(8, 0)), Fact::Supertrait(0, 9));
        prop_assert_eq!(build_from(&forward), build_from(&backward));
        prop_assert_eq!(build_from(&forward), Err(unknown(8, FactKind::DynUse)));
    }
}

#[test]
fn draw_reaches_every_value_below_its_bound() {
    let mut state = 1_u64;
    let draws: Vec<u32> = (0..128).map(|_| draw(&mut state, 3)).collect();
    assert!(
        draws.iter().all(|value| *value < 3),
        "a draw left its range"
    );
    let distinct: BTreeSet<u32> = draws.iter().copied().collect();
    assert_eq!(
        distinct,
        BTreeSet::from([0, 1, 2]),
        "the generator collapsed"
    );
}
