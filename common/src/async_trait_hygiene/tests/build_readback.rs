//! Reads every supplied fact back out of the built index.
//!
//! This is the P-FAITHFUL check: every fact the generator supplied must be
//! readable through the accessors, and the index must hold nothing the facts
//! did not supply.

use std::collections::{BTreeMap, BTreeSet};

use super::build_props::{
    Fact,
    foreign_alias_shape,
    foreign_dispatch,
    local_alias_shape,
    local_dispatch,
};
use crate::async_trait_hygiene::AsyncTraitFamilyIndex;

/// Reads every fact back out of the index and compares with the input.
///
/// This checks both halves of P-FAITHFUL: every supplied fact is readable, and
/// the index holds nothing the facts did not supply.
pub(crate) fn assert_faithful(facts: &[Fact], index: &AsyncTraitFamilyIndex<u32, u32>) {
    assert_traits_read_back(facts, index);
    assert_dyn_uses_read_back(facts, index);
    assert_supertraits_read_back(facts, index);
    assert_impls_read_back(facts, index);
    assert_methods_read_back(facts, index);
    assert_aliases_read_back(facts, index);
}

/// Compares every recorded trait with the facts.
fn assert_traits_read_back(facts: &[Fact], index: &AsyncTraitFamilyIndex<u32, u32>) {
    let facts_map: BTreeMap<u32, (&str, u32, String, bool)> = facts
        .iter()
        .filter_map(|fact| match fact {
            Fact::Trait(key, name, parent) | Fact::ExpandedTrait(key, name, parent) => Some((
                *key,
                (
                    *name,
                    *parent,
                    format!("crate::{name}"),
                    matches!(fact, Fact::ExpandedTrait(..)),
                ),
            )),
            _ => None,
        })
        .collect();
    let recorded: BTreeMap<u32, (&str, u32, String, bool)> = index
        .traits()
        .filter_map(|key| {
            index.trait_info(key).map(|info| {
                (
                    *key,
                    (
                        info.name(),
                        *info.parent(),
                        info.def_path().to_owned(),
                        info.is_from_expansion(),
                    ),
                )
            })
        })
        .collect();
    assert_eq!(recorded, facts_map, "traits differ");
}

/// Compares every dyn-use set with the facts.
fn assert_dyn_uses_read_back(facts: &[Fact], index: &AsyncTraitFamilyIndex<u32, u32>) {
    assert_set_family_read_back(facts, index, SetFamily::DynUses);
}

/// Compares every supertrait set with the facts.
fn assert_supertraits_read_back(facts: &[Fact], index: &AsyncTraitFamilyIndex<u32, u32>) {
    assert_set_family_read_back(facts, index, SetFamily::Supertraits);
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

/// The keyed set family a read-back check covers.
#[derive(Clone, Copy)]
enum SetFamily {
    /// Sites where a trait is used behind `dyn`.
    DynUses,
    /// Supertraits declared by a trait.
    Supertraits,
}

/// Compares one keyed set family with the facts, owners included.
///
/// The owners include the keys the index itself records, so an entry under a
/// key the facts never named fails rather than being skipped.
fn assert_set_family_read_back(
    facts: &[Fact],
    index: &AsyncTraitFamilyIndex<u32, u32>,
    family: SetFamily,
) {
    let (label, expected, owners): (&str, BTreeMap<u32, BTreeSet<u32>>, Vec<u32>) = match family {
        SetFamily::DynUses => (
            "dyn use sites",
            fold_sets(facts, |fact| match fact {
                Fact::DynUse(key, site) => Some((*key, *site)),
                _ => None,
            }),
            index
                .dyn_uses()
                .copied()
                .chain(index.traits().copied())
                .collect(),
        ),
        SetFamily::Supertraits => (
            "supertraits",
            fold_sets(facts, |fact| match fact {
                Fact::Supertrait(from, to) => Some((*from, *to)),
                _ => None,
            }),
            index
                .supertrait_owners()
                .copied()
                .chain(index.traits().copied())
                .collect(),
        ),
    };
    let recorded_of = |key: u32| -> BTreeSet<u32> {
        match family {
            SetFamily::DynUses => index.dyn_use_sites(&key).copied().collect(),
            SetFamily::Supertraits => index.supertraits_of(&key).copied().collect(),
        }
    };
    for key in owners.into_iter().collect::<BTreeSet<u32>>() {
        let wanted = expected.get(&key).cloned().unwrap_or_default();
        assert_eq!(recorded_of(key), wanted, "{label} for {key} differ");
    }
}

/// Compares every impl with the facts, including its bound.
fn assert_impls_read_back(facts: &[Fact], index: &AsyncTraitFamilyIndex<u32, u32>) {
    let expected: BTreeMap<u32, ((u32, u32), bool)> = facts
        .iter()
        .filter_map(|fact| match fact {
            Fact::Impl(key, trait_key, bound) | Fact::ExpandedImpl(key, trait_key, bound) => {
                Some((
                    *key,
                    ((*trait_key, *bound), matches!(fact, Fact::ExpandedImpl(..))),
                ))
            }
            _ => None,
        })
        .collect();
    for (key, ((trait_key, bound), expanded)) in &expected {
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
        assert_eq!(
            info.is_from_expansion(),
            *expanded,
            "impl {key} expansion flag differs"
        );
    }
    assert_eq!(index.impls().count(), expected.len(), "impl count differs");
}

/// Compares every method key and shape with the facts.
fn assert_methods_read_back(facts: &[Fact], index: &AsyncTraitFamilyIndex<u32, u32>) {
    let expected: BTreeSet<(u32, u32, String, u32, String, String)> = facts
        .iter()
        .filter_map(|fact| match fact {
            Fact::Method(trait_key, method_key) => Some((
                *trait_key,
                *method_key,
                String::from("run"),
                *method_key,
                format!("{:?}", foreign_alias_shape()),
                format!("{:?}", foreign_dispatch()),
            )),
            Fact::MethodLocal(trait_key, method_key, alias_key) => Some((
                *trait_key,
                *method_key,
                String::from("run"),
                *method_key,
                format!("{:?}", local_alias_shape(*alias_key)),
                format!("{:?}", local_dispatch()),
            )),
            _ => None,
        })
        .collect();
    let recorded: BTreeSet<(u32, u32, String, u32, String, String)> = index
        .traits()
        .flat_map(|trait_key| {
            index.methods_of(trait_key).map(move |(method_key, shape)| {
                (
                    *trait_key,
                    *method_key,
                    shape.name().to_owned(),
                    *shape.return_site(),
                    format!("{:?}", shape.return_shape()),
                    format!("{:?}", shape.dispatch()),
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
