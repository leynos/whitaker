//! Named caller-defect cases for the family index builder (P-WELLFORMED table).
//!
//! Each case injects exactly one defect and asserts both the reported variant
//! and the offending key, so a check that silently stops running fails here.

use rstest::rstest;

use super::support::database_family;
use crate::async_trait_hygiene::{
    AliasRef,
    AsyncMethodShape,
    AsyncTraitFamilyFacts,
    BoxedFutureAliasInfo,
    FactKind,
    FamilyIndexError,
    ImplInfo,
    MethodDispatch,
    MethodKey,
    ReturnShape,
    SelfTyKind,
    SendBound,
    TraitInfo,
};

/// Builds a fact set with one trait and one dangling supertrait.
fn dangling_supertrait() -> AsyncTraitFamilyFacts<u32, u32> {
    let mut facts = AsyncTraitFamilyFacts::new();
    facts.add_trait(1, TraitInfo::new("Tool", "crate::Tool", 0, false));
    facts.add_supertrait(1, 9);
    facts
}

/// Builds a fact set whose `dyn` use names an unrecorded trait.
fn dangling_dyn_use() -> AsyncTraitFamilyFacts<u32, u32> {
    let mut facts = AsyncTraitFamilyFacts::new();
    facts.add_trait(1, TraitInfo::new("Tool", "crate::Tool", 0, false));
    facts.add_dyn_use(9, 1);
    facts
}

/// Builds a fact set whose impl names an unrecorded trait.
fn dangling_impl_trait() -> AsyncTraitFamilyFacts<u32, u32> {
    let mut facts = AsyncTraitFamilyFacts::new();
    facts.add_trait(1, TraitInfo::new("Tool", "crate::Tool", 0, false));
    facts.add_impl(
        2,
        ImplInfo::new(9, SelfTyKind::Other, "crate::impls", false),
    );
    facts
}

/// Builds a fact set whose impl bound names an unrecorded trait.
fn dangling_impl_bound() -> AsyncTraitFamilyFacts<u32, u32> {
    let mut facts = AsyncTraitFamilyFacts::new();
    facts.add_trait(1, TraitInfo::new("Tool", "crate::Tool", 0, false));
    facts.add_impl(
        2,
        ImplInfo::new(
            1,
            SelfTyKind::TypeParam {
                bounds: std::collections::BTreeSet::from([9]),
            },
            "crate::impls",
            false,
        ),
    );
    facts
}

/// Builds a fact set whose method return names an unrecorded alias.
fn dangling_return_alias() -> AsyncTraitFamilyFacts<u32, u32> {
    let mut facts = AsyncTraitFamilyFacts::new();
    facts.add_trait(1, TraitInfo::new("Tool", "crate::Tool", 0, false));
    facts.add_method_shape(
        MethodKey::new(1, 5),
        AsyncMethodShape::new(
            "run",
            ReturnShape::BoxedFutureAlias {
                alias: AliasRef::Local(9),
                send: SendBound::Send,
                lifetime: crate::async_trait_hygiene::LifetimeBound::Absent,
            },
            1,
            MethodDispatch::new(true, 1, false),
        ),
    );
    facts
}

/// Builds a fact set recording the same trait key twice.
fn duplicate_trait() -> AsyncTraitFamilyFacts<u32, u32> {
    let mut facts = AsyncTraitFamilyFacts::new();
    facts.add_trait(1, TraitInfo::new("Tool", "crate::Tool", 0, false));
    facts.add_trait(1, TraitInfo::new("Tool", "crate::Tool", 0, false));
    facts
}

/// Builds a fact set recording one key as both a trait and an impl.
fn trait_and_impl() -> AsyncTraitFamilyFacts<u32, u32> {
    let mut facts = AsyncTraitFamilyFacts::new();
    facts.add_trait(1, TraitInfo::new("Tool", "crate::Tool", 0, false));
    facts.add_impl(
        1,
        ImplInfo::new(1, SelfTyKind::Other, "crate::impls", false),
    );
    facts
}

/// Builds a fact set with a recorded alias so the method reference resolves.
fn recorded_alias() -> AsyncTraitFamilyFacts<u32, u32> {
    let mut facts = AsyncTraitFamilyFacts::new();
    facts.add_trait(1, TraitInfo::new("Tool", "crate::Tool", 0, false));
    facts.add_boxed_future_alias(
        3,
        BoxedFutureAliasInfo::new("BoxFuture", "crate::BoxFuture", SendBound::Send, true),
    );
    facts.add_method_shape(
        MethodKey::new(1, 5),
        AsyncMethodShape::new(
            "run",
            ReturnShape::BoxedFutureAlias {
                alias: AliasRef::Local(3),
                send: SendBound::Send,
                lifetime: crate::async_trait_hygiene::LifetimeBound::Absent,
            },
            1,
            MethodDispatch::new(true, 1, false),
        ),
    );
    facts
}

#[rstest]
#[case::supertrait(dangling_supertrait(), 9, FactKind::Trait, FactKind::Supertrait)]
#[case::dyn_use(dangling_dyn_use(), 9, FactKind::Trait, FactKind::DynUse)]
#[case::impl_trait(dangling_impl_trait(), 9, FactKind::Trait, FactKind::Impl)]
#[case::impl_bound(dangling_impl_bound(), 9, FactKind::Trait, FactKind::ImplBound)]
#[case::return_alias(dangling_return_alias(), 9, FactKind::Alias, FactKind::ReturnAlias)]
fn unknown_key_is_rejected(
    #[case] facts: AsyncTraitFamilyFacts<u32, u32>,
    #[case] key: u32,
    #[case] expected: FactKind,
    #[case] referenced_by: FactKind,
) {
    let error = facts.build().expect_err("the fact set is malformed");
    assert_eq!(
        error,
        FamilyIndexError::UnknownKey {
            key,
            expected,
            referenced_by,
        }
    );
}

#[rstest]
#[case::duplicate_trait(duplicate_trait(), FactKind::Trait, FactKind::Trait)]
#[case::trait_and_impl(trait_and_impl(), FactKind::Trait, FactKind::Impl)]
fn duplicate_key_is_rejected(
    #[case] facts: AsyncTraitFamilyFacts<u32, u32>,
    #[case] first: FactKind,
    #[case] second: FactKind,
) {
    let error = facts.build().expect_err("the fact set is malformed");
    assert_eq!(
        error,
        FamilyIndexError::DuplicateKey {
            key: 1,
            first,
            second,
        }
    );
}

#[rstest]
fn well_formed_facts_build(database_family: AsyncTraitFamilyFacts<u32, u32>) {
    assert!(recorded_alias().build().is_ok());
    assert!(database_family.build().is_ok());
}
