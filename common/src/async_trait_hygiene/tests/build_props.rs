//! Property coverage of the builder: fidelity, defect rejection, and order.
//!
//! P-FAITHFUL: every supplied fact reads back through the accessors.
//! P-WELLFORMED: injecting exactly one defect yields the matching error.
//! P-ORDER: any permutation of the same fact sequence builds an equal index.

use std::collections::{BTreeMap, BTreeSet};

use proptest::prelude::*;

use super::support::{assert_well_formed, draw};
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
enum Fact {
    Trait(u32, &'static str, u32),
    DynUse(u32, u32),
    Supertrait(u32, u32),
    Alias(u32),
    Method(u32, u32),
    MethodLocal(u32, u32, u32),
    Impl(u32, u32, u32),
}

/// Builds an index from a fact sequence in the order given.
fn build_from(facts: &[Fact]) -> Result<AsyncTraitFamilyIndex<u32, u32>, FamilyIndexError<u32>> {
    let mut builder: AsyncTraitFamilyFacts<u32, u32> = AsyncTraitFamilyFacts::new();
    for fact in facts {
        match *fact {
            Fact::Trait(key, name, parent) => {
                builder.add_trait(
                    key,
                    TraitInfo::new(name, format!("crate::{name}"), parent, false),
                );
            }
            Fact::DynUse(key, site) => builder.add_dyn_use(key, site),
            Fact::Supertrait(from, to) => builder.add_supertrait(from, to),
            Fact::Alias(key) => builder.add_boxed_future_alias(
                key,
                BoxedFutureAliasInfo::new("BoxFuture", "crate::BoxFuture", SendBound::Send, true),
            ),
            Fact::MethodLocal(trait_key, method_key, alias_key) => builder.add_method_shape(
                MethodKey::new(trait_key, method_key),
                AsyncMethodShape::new(
                    "run",
                    ReturnShape::BoxedFutureAlias {
                        alias: AliasRef::Local(alias_key),
                        send: SendBound::Send,
                        lifetime: LifetimeBound::Absent,
                    },
                    method_key,
                    MethodDispatch::new(true, 1, false),
                ),
            ),
            Fact::Method(trait_key, method_key) => builder.add_method_shape(
                MethodKey::new(trait_key, method_key),
                AsyncMethodShape::new(
                    "run",
                    ReturnShape::BoxedFutureAlias {
                        alias: crate::async_trait_hygiene::AliasRef::Foreign {
                            def_path: "futures::future::BoxFuture".to_owned(),
                        },
                        send: SendBound::Send,
                        lifetime: LifetimeBound::Absent,
                    },
                    method_key,
                    MethodDispatch::new(true, 1, false),
                ),
            ),
            Fact::Impl(key, trait_key, bound) => builder.add_impl(
                key,
                ImplInfo::new(
                    trait_key,
                    SelfTyKind::TypeParam {
                        bounds: BTreeSet::from([bound]),
                    },
                    "crate::impls",
                    false,
                ),
            ),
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
        Fact::Trait(3, "NativeTool", 1),
    ];
    for _ in 0..draw(&mut state, 4) {
        facts.push(Fact::DynUse(draw(&mut state, 3), draw(&mut state, 8)));
    }
    for _ in 0..draw(&mut state, 4) {
        facts.push(Fact::Supertrait(draw(&mut state, 3), draw(&mut state, 3)));
    }
    facts.push(Fact::Alias(10));
    facts.push(Fact::Method(draw(&mut state, 3), 11 + draw(&mut state, 5)));
    for slot in 0..draw(&mut state, 5) {
        facts.push(Fact::Impl(
            20 + slot,
            draw(&mut state, 3),
            draw(&mut state, 4),
        ));
    }
    facts
}

/// Reads every fact back out of the index and compares with the input.
///
/// This checks both halves of P-FAITHFUL: every supplied fact is readable, and
/// the index holds nothing the facts did not supply.
fn assert_faithful(facts: &[Fact], index: &AsyncTraitFamilyIndex<u32, u32>) {
    assert_traits_read_back(facts, index);
    assert_dyn_uses_read_back(facts, index);
    assert_supertraits_read_back(facts, index);
    assert_impls_read_back(facts, index);
    assert_methods_read_back(facts, index);
    assert_aliases_read_back(facts, index);
}

/// Compares every recorded trait with the facts.
fn assert_traits_read_back(facts: &[Fact], index: &AsyncTraitFamilyIndex<u32, u32>) {
    let facts_map: BTreeMap<u32, (&str, u32)> = facts
        .iter()
        .filter_map(|fact| match fact {
            Fact::Trait(key, name, parent) => Some((*key, (*name, *parent))),
            _ => None,
        })
        .collect();
    let recorded: BTreeMap<u32, (&str, u32, String)> = index
        .traits()
        .filter_map(|key| {
            index.trait_info(key).map(|info| {
                (
                    *key,
                    (info.name(), *info.parent(), info.def_path().to_owned()),
                )
            })
        })
        .collect();
    let expected: BTreeMap<u32, (&str, u32, String)> = facts_map
        .into_iter()
        .map(|(key, (name, parent))| (key, (name, parent, format!("crate::{name}"))))
        .collect();
    assert_eq!(recorded, expected, "traits differ");
}

/// Compares every dyn-use set with the facts.
fn assert_dyn_uses_read_back(facts: &[Fact], index: &AsyncTraitFamilyIndex<u32, u32>) {
    let expected = fold_sets(facts, |fact| match fact {
        Fact::DynUse(key, site) => Some((*key, *site)),
        _ => None,
    });
    assert_sets_read_back(index, &expected, "dyn use sites", |subject, key| {
        subject.dyn_use_sites(&key).copied().collect()
    });
}

/// Compares every supertrait set with the facts.
fn assert_supertraits_read_back(facts: &[Fact], index: &AsyncTraitFamilyIndex<u32, u32>) {
    let expected = fold_sets(facts, |fact| match fact {
        Fact::Supertrait(from, to) => Some((*from, *to)),
        _ => None,
    });
    assert_sets_read_back(index, &expected, "supertraits", |subject, key| {
        subject.supertraits_of(&key).copied().collect()
    });
}

/// Folds a fact's key/value pairs into sets keyed by the first element.
fn fold_sets(
    facts: &[Fact],
    extract: impl Fn(&Fact) -> Option<(u32, u32)>,
) -> BTreeMap<u32, BTreeSet<u32>> {
    facts
        .iter()
        .filter_map(extract)
        .fold(BTreeMap::new(), |mut acc, (key, value)| {
            acc.entry(key).or_default().insert(value);
            acc
        })
}

/// Compares one keyed set family with what the index reports.
fn assert_sets_read_back(
    subject: &AsyncTraitFamilyIndex<u32, u32>,
    expected: &BTreeMap<u32, BTreeSet<u32>>,
    label: &str,
    recorded: impl Fn(&AsyncTraitFamilyIndex<u32, u32>, u32) -> BTreeSet<u32>,
) {
    for key in subject.traits() {
        let wanted = expected.get(key).cloned().unwrap_or_default();
        assert_eq!(recorded(subject, *key), wanted, "{label} for {key} differ");
    }
}

/// Compares every impl with the facts, including its bound.
fn assert_impls_read_back(facts: &[Fact], index: &AsyncTraitFamilyIndex<u32, u32>) {
    let expected: BTreeMap<u32, (u32, u32)> = facts
        .iter()
        .filter_map(|fact| match fact {
            Fact::Impl(key, trait_key, bound) => Some((*key, (*trait_key, *bound))),
            _ => None,
        })
        .collect();
    for (key, (trait_key, bound)) in &expected {
        let info = index
            .impl_info(key)
            .expect("a supplied impl must read back");
        assert_eq!(
            info.trait_key(),
            trait_key,
            "impl {key} names another trait"
        );
        let bounds: BTreeSet<u32> = info
            .self_ty()
            .type_param_bounds()
            .map(|bounds| bounds.iter().copied().collect())
            .unwrap_or_default();
        assert_eq!(bounds, BTreeSet::from([*bound]), "impl {key} bounds differ");
        assert_eq!(info.def_path(), "crate::impls", "impl {key} path differs");
    }
    assert_eq!(index.impls().count(), expected.len(), "impl count differs");
}

/// Compares every method key and shape with the facts.
fn assert_methods_read_back(facts: &[Fact], index: &AsyncTraitFamilyIndex<u32, u32>) {
    let expected: BTreeSet<(u32, u32, String, u32)> = facts
        .iter()
        .filter_map(|fact| match fact {
            Fact::Method(trait_key, method_key) | Fact::MethodLocal(trait_key, method_key, _) => {
                Some((*trait_key, *method_key, String::from("run"), *method_key))
            }
            _ => None,
        })
        .collect();
    let recorded: BTreeSet<(u32, u32, String, u32)> = index
        .traits()
        .flat_map(|trait_key| {
            index.methods_of(trait_key).map(move |(method_key, shape)| {
                (
                    *trait_key,
                    *method_key,
                    shape.name().to_owned(),
                    *shape.return_site(),
                )
            })
        })
        .collect();
    assert_eq!(recorded, expected, "method shapes differ");
}

/// Compares every recorded alias with the facts.
fn assert_aliases_read_back(facts: &[Fact], index: &AsyncTraitFamilyIndex<u32, u32>) {
    let expected: BTreeSet<u32> = facts
        .iter()
        .filter_map(|fact| match fact {
            Fact::Alias(key) => Some(*key),
            _ => None,
        })
        .collect();
    let recorded: BTreeSet<u32> = index.boxed_future_aliases().map(|(key, _)| *key).collect();
    assert_eq!(recorded, expected, "alias keys differ");
    for key in &expected {
        let info = index
            .boxed_future_alias(key)
            .expect("a supplied alias must read back");
        assert_eq!(info.name(), "BoxFuture", "alias {key} name differs");
        assert_eq!(
            info.def_path(),
            "crate::BoxFuture",
            "alias {key} path differs"
        );
        assert!(info.send().is_send(), "alias {key} lost its Send bound");
        assert!(info.has_lifetime_param(), "alias {key} lost its lifetime");
    }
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
