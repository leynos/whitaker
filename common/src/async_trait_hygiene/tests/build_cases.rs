//! Named caller-defect cases for the family index builder (P-WELLFORMED table).
//!
//! Each case injects exactly one defect into a baseline fact set and asserts
//! both the reported variant and the offending key, so a check that silently
//! stops running fails here.

use std::collections::BTreeSet;

use rstest::rstest;

use crate::async_trait_hygiene::{
    AliasRef,
    AsyncMethodShape,
    AsyncTraitFamilyFacts,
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

/// The defect a case injects into the baseline fact set.
#[derive(Clone, Copy, Debug)]
enum Defect {
    /// A supertrait names a trait that was never recorded.
    DanglingSupertrait,
    /// A `dyn` use names a trait that was never recorded.
    DanglingDynUse,
    /// An impl names a trait that was never recorded.
    DanglingImplTrait,
    /// A type-parameter bound names a trait that was never recorded.
    DanglingImplBound,
    /// A method return names an alias that was never recorded.
    DanglingReturnAlias,
    /// The same trait key is recorded twice.
    DuplicateTrait,
    /// One key is recorded as both a trait and an impl.
    TraitRecordedAsImpl,
}

/// Builds the baseline fact set: one recorded trait.
fn baseline() -> AsyncTraitFamilyFacts<u32, u32> {
    let mut facts = AsyncTraitFamilyFacts::new();
    facts.add_trait(1, TraitInfo::new("Tool", "crate::Tool", 0, false));
    facts
}

/// Builds a method shape whose return names the given local alias key.
fn method_returning_alias(alias: u32) -> AsyncMethodShape<u32, u32> {
    AsyncMethodShape::new(
        "run",
        ReturnShape::BoxedFutureAlias {
            alias: AliasRef::Local(alias),
            send: SendBound::Send,
            lifetime: LifetimeBound::Absent,
        },
        1,
        MethodDispatch::new(true, 1, false),
    )
}

/// Builds the fact set one injected defect denotes.
fn facts_with(defect: Defect) -> AsyncTraitFamilyFacts<u32, u32> {
    let mut facts = baseline();
    match defect {
        Defect::DanglingSupertrait => facts.add_supertrait(1, 9),
        Defect::DanglingDynUse => facts.add_dyn_use(9, 1),
        Defect::DanglingImplTrait => {
            facts.add_impl(
                2,
                ImplInfo::new(9, SelfTyKind::Other, "crate::impls", false),
            );
        }
        Defect::DanglingImplBound => facts.add_impl(
            2,
            ImplInfo::new(
                1,
                SelfTyKind::TypeParam {
                    bounds: BTreeSet::from([9]),
                },
                "crate::impls",
                false,
            ),
        ),
        Defect::DanglingReturnAlias => {
            facts.add_method_shape(MethodKey::new(1, 5), method_returning_alias(9));
        }
        Defect::DuplicateTrait => {
            facts.add_trait(1, TraitInfo::new("Tool", "crate::Tool", 0, false));
        }
        Defect::TraitRecordedAsImpl => {
            facts.add_impl(
                1,
                ImplInfo::new(1, SelfTyKind::Other, "crate::impls", false),
            );
        }
    }
    facts
}

#[rstest]
#[case::supertrait(Defect::DanglingSupertrait, 9, FactKind::Trait, FactKind::Supertrait)]
#[case::dyn_use(Defect::DanglingDynUse, 9, FactKind::Trait, FactKind::DynUse)]
#[case::impl_trait(Defect::DanglingImplTrait, 9, FactKind::Trait, FactKind::Impl)]
#[case::impl_bound(Defect::DanglingImplBound, 9, FactKind::Trait, FactKind::ImplBound)]
#[case::return_alias(Defect::DanglingReturnAlias, 9, FactKind::Alias, FactKind::ReturnAlias)]
fn unknown_key_is_rejected(
    #[case] defect: Defect,
    #[case] key: u32,
    #[case] expected: FactKind,
    #[case] referenced_by: FactKind,
) {
    let error = facts_with(defect)
        .build()
        .expect_err("the fact set is malformed");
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
#[case::duplicate_trait(Defect::DuplicateTrait, FactKind::Trait, FactKind::Trait)]
#[case::trait_and_impl(Defect::TraitRecordedAsImpl, FactKind::Trait, FactKind::Impl)]
fn duplicate_key_is_rejected(
    #[case] defect: Defect,
    #[case] first: FactKind,
    #[case] second: FactKind,
) {
    let error = facts_with(defect)
        .build()
        .expect_err("the fact set is malformed");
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
fn a_recorded_alias_reference_builds() {
    let mut facts = baseline();
    facts.add_boxed_future_alias(
        3,
        BoxedFutureAliasInfo::new("BoxFuture", "crate::BoxFuture", SendBound::Send, true),
    );
    facts.add_method_shape(MethodKey::new(1, 5), method_returning_alias(3));
    assert!(facts.build().is_ok());
}
