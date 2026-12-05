//! The sealed family index and its queries.
//!
//! Every field is private and there is no public constructor: an index exists
//! only as the output of [`AsyncTraitFamilyFacts::build_with`], so its
//! representation invariants hold by construction. Queries never return data
//! in insertion or hash order: key-ordered queries borrow in ascending key
//! order, `dyn_use_sites` yields sites in ascending site order, `anomalies`
//! orders by enum variant before fields, and `is_dyn_required` and
//! `impl_counts` return values.
//!
//! [`AsyncTraitFamilyFacts::build_with`]: super::AsyncTraitFamilyFacts::build_with

use std::collections::{BTreeMap, BTreeSet};

use super::{
    derive::{DerivedFamilies, FamilyAnomaly, SiblingMatch},
    facts::{AsyncMethodShape, BoxedFutureAliasInfo, ImplCounts, ImplInfo, TraitInfo},
    policy::FamilyNamingPolicy,
};

/// A crate-local index of async interface families.
///
/// The index records the facts a caller supplied and the fields derived from
/// them: which traits must stay dyn-compatible, which trait is the native
/// sibling of which, which impls are blanket adapters, how many impls each
/// trait has, and which naming anomalies exist.
///
/// # Examples
///
/// ```
/// use whitaker_common::async_trait_hygiene::{AsyncTraitFamilyFacts, TraitInfo};
///
/// let mut facts: AsyncTraitFamilyFacts<u32, u32> = AsyncTraitFamilyFacts::new();
/// facts.add_trait(1, TraitInfo::new("Database", "crate::Database", 0, false));
/// let index = facts.build().expect("a well-formed fact set");
/// assert_eq!(index.traits().copied().collect::<Vec<_>>(), vec![1]);
/// assert!(!index.is_dyn_required(&1));
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AsyncTraitFamilyIndex<K, S> {
    traits: BTreeMap<K, TraitInfo<K>>,
    dyn_uses: BTreeMap<K, BTreeSet<S>>,
    supertraits: BTreeMap<K, BTreeSet<K>>,
    dyn_required: BTreeSet<K>,
    boxed_future_aliases: BTreeMap<K, BoxedFutureAliasInfo>,
    method_shapes: BTreeMap<K, BTreeMap<K, AsyncMethodShape<K, S>>>,
    impls: BTreeMap<K, ImplInfo<K>>,
    impls_of: BTreeMap<K, BTreeSet<K>>,
    impl_counts: BTreeMap<K, ImplCounts>,
    adapter_impls: BTreeMap<K, BTreeSet<K>>,
    native_siblings: BTreeMap<K, SiblingMatch<K>>,
    native_of: BTreeMap<K, BTreeSet<K>>,
    anomalies: BTreeSet<FamilyAnomaly<K>>,
    policy: FamilyNamingPolicy,
}

impl<K, S> AsyncTraitFamilyIndex<K, S> {
    /// Assembles an index from validated facts and their derivations.
    pub(crate) fn assemble(
        facts: super::builder::IndexedFacts<K, S>,
        derived: DerivedFamilies<K>,
        policy: FamilyNamingPolicy,
    ) -> Self {
        let super::builder::IndexedFacts {
            traits,
            dyn_uses,
            supertraits,
            dyn_required,
            boxed_future_aliases,
            method_shapes,
            impls,
        } = facts;
        Self {
            traits,
            dyn_uses,
            supertraits,
            dyn_required,
            boxed_future_aliases,
            method_shapes,
            impls,
            impls_of: derived.impls_of,
            impl_counts: derived.impl_counts,
            adapter_impls: derived.adapter_impls,
            native_siblings: derived.native_siblings,
            native_of: derived.native_of,
            anomalies: derived.anomalies,
            policy,
        }
    }
}

impl<K: Ord, S: Ord> AsyncTraitFamilyIndex<K, S> {
    /// Returns every recorded trait key, in ascending order.
    pub fn traits(&self) -> impl Iterator<Item = &K> { self.traits.keys() }

    /// Returns one trait's metadata, or `None` when the key is unrecorded.
    #[must_use]
    pub fn trait_info(&self, key: &K) -> Option<&TraitInfo<K>> { self.traits.get(key) }

    /// Returns every trait used behind `dyn`, in ascending order.
    pub fn dyn_uses(&self) -> impl Iterator<Item = &K> { self.dyn_uses.keys() }

    /// Returns the `dyn` use sites recorded for a trait, in ascending order.
    pub fn dyn_use_sites(&self, key: &K) -> impl Iterator<Item = &S> {
        self.dyn_uses.get(key).into_iter().flatten()
    }

    /// Returns every trait that declares supertraits, in ascending order.
    pub fn supertrait_owners(&self) -> impl Iterator<Item = &K> { self.supertraits.keys() }

    /// Returns a trait's declared supertraits, in ascending order.
    pub fn supertraits_of(&self, key: &K) -> impl Iterator<Item = &K> {
        self.supertraits.get(key).into_iter().flatten()
    }

    /// Reports whether a trait must stay dyn-compatible.
    #[must_use]
    pub fn is_dyn_required(&self, key: &K) -> bool { self.dyn_required.contains(key) }

    /// Returns every dyn-required trait, in ascending order.
    pub fn dyn_required(&self) -> impl Iterator<Item = &K> { self.dyn_required.iter() }

    /// Returns every boxed-future alias with its key, in ascending order.
    pub fn boxed_future_aliases(&self) -> impl Iterator<Item = (&K, &BoxedFutureAliasInfo)> {
        self.boxed_future_aliases.iter()
    }

    /// Returns one boxed-future alias, or `None` when the key is unrecorded.
    #[must_use]
    pub fn boxed_future_alias(&self, key: &K) -> Option<&BoxedFutureAliasInfo> {
        self.boxed_future_aliases.get(key)
    }

    /// Returns one trait's method keys and shapes, in method-key order.
    ///
    /// The key is returned with its shape so a caller can reach the item,
    /// for example through `tcx.def_span`.
    pub fn methods_of(&self, trait_key: &K) -> impl Iterator<Item = (&K, &AsyncMethodShape<K, S>)> {
        self.method_shapes.get(trait_key).into_iter().flatten()
    }

    /// Returns every recorded impl key, in ascending order.
    pub fn impls(&self) -> impl Iterator<Item = &K> { self.impls.keys() }

    /// Returns one impl's metadata, or `None` when the key is unrecorded.
    #[must_use]
    pub fn impl_info(&self, key: &K) -> Option<&ImplInfo<K>> { self.impls.get(key) }

    /// Returns the impl keys implementing a trait, in ascending order.
    pub fn impls_of(&self, trait_key: &K) -> impl Iterator<Item = &K> {
        self.impls_of.get(trait_key).into_iter().flatten()
    }

    /// Returns how a trait's native sibling was matched, if it has candidates.
    #[must_use]
    pub fn native_sibling_of(&self, dyn_trait: &K) -> Option<&SiblingMatch<K>> {
        self.native_siblings.get(dyn_trait)
    }

    /// Returns the dyn-facing traits naming a native trait, in ascending order.
    pub fn native_of(&self, native_trait: &K) -> impl Iterator<Item = &K> {
        self.native_of.get(native_trait).into_iter().flatten()
    }

    /// Returns the blanket adapter impls of a dyn-facing trait.
    pub fn adapters_of(&self, dyn_trait: &K) -> impl Iterator<Item = &K> {
        self.adapter_impls.get(dyn_trait).into_iter().flatten()
    }

    /// Returns a trait's impl counts, or the zero count when it has none.
    #[must_use]
    pub fn impl_counts(&self, trait_key: &K) -> ImplCounts {
        self.impl_counts.get(trait_key).copied().unwrap_or_default()
    }

    /// Returns every recorded naming anomaly, in ascending order.
    ///
    /// # Examples
    ///
    /// ```
    /// use whitaker_common::async_trait_hygiene::{AsyncTraitFamilyFacts, TraitInfo};
    ///
    /// let mut facts: AsyncTraitFamilyFacts<u32, u32> = AsyncTraitFamilyFacts::new();
    /// facts.add_trait(1, TraitInfo::new("Database", "crate::Database", 0, false));
    /// let index = facts.build().expect("a well-formed fact set");
    /// assert_eq!(index.anomalies().count(), 0);
    /// ```
    pub fn anomalies(&self) -> impl Iterator<Item = &FamilyAnomaly<K>> { self.anomalies.iter() }

    /// Returns the naming policy this index was built with.
    #[must_use]
    pub const fn policy(&self) -> &FamilyNamingPolicy { &self.policy }
}
