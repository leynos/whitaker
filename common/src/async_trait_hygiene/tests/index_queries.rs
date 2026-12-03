//! Accessor behaviour for the family index (T-QUERIES).

use std::collections::BTreeSet;

use googletest::prelude::*;
use pretty_assertions::assert_eq;
use rstest::rstest;

use super::support::{add_native_family, database_family};
use crate::async_trait_hygiene::{
    AsyncMethodShape,
    AsyncTraitFamilyFacts,
    FactKind,
    FamilyIndexError,
    FamilyNamingPolicy,
    ImplCounts,
    LifetimeBound,
    MethodDispatch,
    MethodKey,
    ReturnShape,
    SendBound,
    SiblingMatch,
    TraitInfo,
};

#[rstest]
fn shape_helpers_answer_for_every_variant() {
    assert!(ReturnShape::<u32>::AsyncFn.is_async(), "async fn is async");
    assert!(
        !ReturnShape::<u32>::NotAsync.is_async(),
        "not-async is not async"
    );
    assert!(
        !ReturnShape::<u32>::AsyncFn.is_boxed(),
        "async fn is not boxed"
    );
    let native = ReturnShape::<u32>::ImplFuture {
        send: SendBound::Send,
        lifetime: LifetimeBound::Absent,
    };
    assert!(!native.is_boxed(), "a native future is not boxed");
    let boxed = ReturnShape::<u32>::RawBoxedFuture {
        send: SendBound::NotSend,
        lifetime: LifetimeBound::Elided,
    };
    assert!(boxed.is_boxed(), "a raw boxed future is boxed");
}

#[rstest]
fn error_key_reports_the_offending_key() {
    let unknown = FamilyIndexError::UnknownKey {
        key: 4,
        expected: FactKind::Trait,
        referenced_by: FactKind::DynUse,
    };
    assert_eq!(unknown.key(), &4, "the unknown-key error keeps its key");
    let duplicate = FamilyIndexError::DuplicateKey {
        key: 9,
        first: FactKind::Trait,
        second: FactKind::Impl,
    };
    assert_eq!(duplicate.key(), &9, "the duplicate error keeps its key");
}

#[rstest]
fn unknown_keys_return_none(database_family: AsyncTraitFamilyFacts<u32, u32>) {
    let index = database_family.build().expect("well formed");
    assert_that!(index.trait_info(&99), none());
    assert_that!(index.impl_info(&99), none());
    assert_that!(index.boxed_future_alias(&99), none());
    assert_that!(index.native_sibling_of(&99), none());
    assert_eq!(index.impl_counts(&99), ImplCounts::default());
}

#[rstest]
fn dyn_use_sites_are_sorted_and_deduplicated() {
    let mut facts = AsyncTraitFamilyFacts::new();
    facts.add_trait(1, TraitInfo::new("Database", "crate::Database", 0, false));
    facts.add_dyn_use(1, 7);
    facts.add_dyn_use(1, 3);
    facts.add_dyn_use(1, 7);
    let index = facts.build().expect("well formed");
    assert_eq!(
        index.dyn_use_sites(&1).copied().collect::<Vec<_>>(),
        vec![3, 7]
    );
}

#[rstest]
fn supertraits_and_traits_iterate_in_key_order(database_family: AsyncTraitFamilyFacts<u32, u32>) {
    let mut facts = database_family;
    facts.add_trait(0, TraitInfo::new("Named", "crate::Named", 10, false));
    facts.add_supertrait(1, 0);
    let index = facts.build().expect("well formed");
    assert_eq!(index.traits().copied().collect::<Vec<_>>(), vec![0, 1, 2]);
    assert_eq!(
        index.supertraits_of(&1).copied().collect::<Vec<_>>(),
        vec![0, 2]
    );
    assert_eq!(
        index.dyn_required().copied().collect::<Vec<_>>(),
        vec![0, 1, 2]
    );
}

#[rstest]
fn impl_queries_report_counts_and_adapters() {
    let mut facts = AsyncTraitFamilyFacts::new();
    add_native_family(&mut facts);
    let index = facts.build().expect("well formed");
    assert_eq!(index.impls().copied().collect::<Vec<_>>(), vec![3, 4]);
    assert_eq!(index.impls_of(&1).copied().collect::<Vec<_>>(), vec![3, 4]);
    assert_eq!(index.impl_counts(&1), ImplCounts::new(1, 1, 0));
    assert_eq!(index.adapters_of(&1).copied().collect::<Vec<_>>(), vec![3]);
    assert_eq!(index.impl_counts(&2), ImplCounts::default());
    assert!(index.impl_info(&4).is_some());
}

#[rstest]
fn method_shapes_are_grouped_by_trait() {
    let mut facts = AsyncTraitFamilyFacts::new();
    add_native_family(&mut facts);
    facts.add_method_shape(
        MethodKey::new(2, 8),
        AsyncMethodShape::new(
            "run",
            ReturnShape::AsyncFn,
            5,
            MethodDispatch::new(true, 1, false),
        ),
    );
    facts.add_method_shape(
        MethodKey::new(2, 6),
        AsyncMethodShape::new(
            "stop",
            ReturnShape::AsyncFn,
            4,
            MethodDispatch::new(true, 0, false),
        ),
    );
    let index = facts.build().expect("well formed");
    let recorded: Vec<(u32, &str)> = index
        .methods_of(&2)
        .map(|(key, shape)| (*key, shape.name()))
        .collect();
    assert_eq!(recorded, vec![(6, "stop"), (8, "run")]);
    assert_eq!(index.methods_of(&1).count(), 0);
}

#[rstest]
fn policy_is_retained_and_applied() {
    let policy = FamilyNamingPolicy::new("Async", true);
    let mut facts = AsyncTraitFamilyFacts::new();
    add_native_family(&mut facts);
    facts.add_trait(6, TraitInfo::new("AsyncTool", "crate::AsyncTool", 5, false));
    let index = facts.build_with(&policy).expect("well formed");
    assert_eq!(index.policy(), &policy);
    assert_eq!(index.native_sibling_of(&1), Some(&SiblingMatch::Unique(6)));
    let native: BTreeSet<u32> = index.native_of(&6).copied().collect();
    assert_eq!(native, BTreeSet::from([1]));
}
