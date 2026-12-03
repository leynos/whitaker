//! Derivations computed once from the recorded facts.
//!
//! Sibling lookup and adapter discovery are pure functions of trait names,
//! parents, and impl self types. Deriving them here — rather than accepting
//! them as facts — makes the index's invariants hold by construction and keeps
//! the states the future lints must report representable: a blanket adapter
//! with no sibling, or an ambiguous `Native*` name, is a finding, not a build
//! failure.

use std::collections::{BTreeMap, BTreeSet};

use super::{
    facts::{ImplCounts, ImplInfo, TraitInfo},
    policy::FamilyNamingPolicy,
};

/// Records how a dyn-facing trait's native sibling was matched.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum SiblingMatch<K> {
    /// Exactly one trait matched the naming convention.
    Unique(K),
    /// More than one trait matched the naming convention.
    Ambiguous(BTreeSet<K>),
}

impl<K> SiblingMatch<K> {
    /// Returns the uniquely matched sibling, if the match was unique.
    ///
    /// # Examples
    ///
    /// ```
    /// use whitaker_common::async_trait_hygiene::SiblingMatch;
    ///
    /// assert_eq!(SiblingMatch::Unique(4_u32).unique(), Some(&4));
    /// ```
    #[must_use]
    pub const fn unique(&self) -> Option<&K> {
        match self {
            Self::Unique(key) => Some(key),
            Self::Ambiguous(_) => None,
        }
    }

    /// Returns an iterator over every candidate the match found.
    ///
    /// # Examples
    ///
    /// ```
    /// use whitaker_common::async_trait_hygiene::SiblingMatch;
    ///
    /// assert_eq!(SiblingMatch::Unique(4_u32).candidates().count(), 1);
    /// ```
    pub fn candidates(&self) -> impl Iterator<Item = &K> {
        let (unique, ambiguous) = match self {
            Self::Unique(key) => (Some(key), None),
            Self::Ambiguous(keys) => (None, Some(keys)),
        };
        unique.into_iter().chain(ambiguous.into_iter().flatten())
    }
}

/// Records a well-formed but questionable family state.
///
/// An anomaly is recorded and queryable; it is never a build failure, because
/// it is exactly what the family lints exist to report.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum FamilyAnomaly<K> {
    /// A dyn-facing trait's native name matched more than one trait.
    AmbiguousNativeSibling {
        /// The dyn-facing trait.
        dyn_trait: K,
        /// Every trait that matched the naming convention.
        candidates: BTreeSet<K>,
    },
    /// One native trait is the sibling of more than one dyn-facing trait.
    ///
    /// # Examples
    ///
    /// ```
    /// use std::collections::BTreeSet;
    ///
    /// use whitaker_common::async_trait_hygiene::FamilyAnomaly;
    ///
    /// let anomaly = FamilyAnomaly::NativeSiblingSharedByMany {
    ///     native_trait: 9_u32,
    ///     dyn_traits: BTreeSet::from([1, 2]),
    /// };
    /// assert!(matches!(
    ///     anomaly,
    ///     FamilyAnomaly::NativeSiblingSharedByMany { .. }
    /// ));
    /// ```
    NativeSiblingSharedByMany {
        /// The shared native trait.
        native_trait: K,
        /// Every dyn-facing trait that names it as a sibling.
        dyn_traits: BTreeSet<K>,
    },
}

/// The sibling and adapter derivations, kept together so the builder can move
/// them into the index in one step.
pub(crate) struct DerivedFamilies<K> {
    /// Native siblings of dyn-facing traits that have candidates.
    pub(crate) native_siblings: BTreeMap<K, SiblingMatch<K>>,
    /// Reverse lookup: native trait to the dyn-facing traits naming it.
    pub(crate) native_of: BTreeMap<K, BTreeSet<K>>,
    /// Adapter impls by dyn-facing trait.
    pub(crate) adapter_impls: BTreeMap<K, BTreeSet<K>>,
    /// Impl keys by the trait they implement.
    pub(crate) impls_of: BTreeMap<K, BTreeSet<K>>,
    /// Impl counts by trait, for traits with at least one impl.
    pub(crate) impl_counts: BTreeMap<K, ImplCounts>,
    /// Anomalies observed while deriving.
    pub(crate) anomalies: BTreeSet<FamilyAnomaly<K>>,
}

/// Derives sibling matches, adapters, impl counts, and anomalies.
pub(crate) fn derive_families<K>(
    traits: &BTreeMap<K, TraitInfo<K>>,
    impls: &BTreeMap<K, ImplInfo<K>>,
    policy: &FamilyNamingPolicy,
) -> DerivedFamilies<K>
where
    K: Ord + Copy,
{
    let native_siblings = derive_siblings(traits, policy);
    let native_of = derive_native_of(&native_siblings);
    let (impls_of, impl_counts) = derive_impl_counts(impls);
    let adapter_impls = derive_adapters(impls, &native_siblings);
    let anomalies = derive_anomalies(&native_siblings, &native_of);
    DerivedFamilies {
        native_siblings,
        native_of,
        adapter_impls,
        impls_of,
        impl_counts,
        anomalies,
    }
}

/// Groups trait keys by their name.
fn traits_by_name<K>(traits: &BTreeMap<K, TraitInfo<K>>) -> BTreeMap<&str, BTreeSet<K>>
where
    K: Ord + Copy,
{
    let mut by_name: BTreeMap<&str, BTreeSet<K>> = BTreeMap::new();
    for (&key, info) in traits {
        by_name.entry(info.name()).or_default().insert(key);
    }
    by_name
}

/// The recorded facts a sibling lookup needs.
struct SiblingLookup<'a, K> {
    traits: &'a BTreeMap<K, TraitInfo<K>>,
    by_name: &'a BTreeMap<&'a str, BTreeSet<K>>,
    policy: &'a FamilyNamingPolicy,
}

impl<K> SiblingLookup<'_, K>
where
    K: Ord + Copy,
{
    /// Returns the traits whose name and module make them candidates.
    fn candidates_for(&self, expected: &str, dyn_key: K, info: &TraitInfo<K>) -> BTreeSet<K> {
        let Some(keys) = self.by_name.get(expected) else {
            return BTreeSet::new();
        };
        keys.iter()
            .copied()
            .filter(|&candidate| candidate != dyn_key)
            .filter(|candidate| {
                self.policy.allows_cross_module_siblings()
                    || self
                        .traits
                        .get(candidate)
                        .is_some_and(|other| other.parent() == info.parent())
            })
            .collect()
    }
}

/// Derives each trait's native-sibling match under the naming policy.
fn derive_siblings<K>(
    traits: &BTreeMap<K, TraitInfo<K>>,
    policy: &FamilyNamingPolicy,
) -> BTreeMap<K, SiblingMatch<K>>
where
    K: Ord + Copy,
{
    let by_name = traits_by_name(traits);
    let lookup = SiblingLookup {
        traits,
        by_name: &by_name,
        policy,
    };
    let mut siblings = BTreeMap::new();
    for (&dyn_key, info) in traits {
        let expected = policy.native_name_for(info.name());
        let candidates = lookup.candidates_for(&expected, dyn_key, info);
        if let Some(matched) = match_candidates(candidates) {
            siblings.insert(dyn_key, matched);
        }
    }
    siblings
}

/// Turns a candidate set into a match, or nothing when it is empty.
fn match_candidates<K>(candidates: BTreeSet<K>) -> Option<SiblingMatch<K>> {
    match candidates.len() {
        0 => None,
        1 => candidates.into_iter().next().map(SiblingMatch::Unique),
        _ => Some(SiblingMatch::Ambiguous(candidates)),
    }
}

/// Inverts the sibling map so a native trait can be found from a dyn trait.
fn derive_native_of<K>(siblings: &BTreeMap<K, SiblingMatch<K>>) -> BTreeMap<K, BTreeSet<K>>
where
    K: Ord + Copy,
{
    let mut native_of: BTreeMap<K, BTreeSet<K>> = BTreeMap::new();
    for (&dyn_key, matched) in siblings {
        for &native_key in matched.candidates() {
            native_of.entry(native_key).or_default().insert(dyn_key);
        }
    }
    native_of
}

/// Groups impl keys by the trait they implement and counts them by self type.
fn derive_impl_counts<K>(
    impls: &BTreeMap<K, ImplInfo<K>>,
) -> (BTreeMap<K, BTreeSet<K>>, BTreeMap<K, ImplCounts>)
where
    K: Ord + Copy,
{
    let mut impls_of: BTreeMap<K, BTreeSet<K>> = BTreeMap::new();
    let mut counts: BTreeMap<K, ImplCounts> = BTreeMap::new();
    for (&impl_key, info) in impls {
        impls_of
            .entry(*info.trait_key())
            .or_default()
            .insert(impl_key);
        counts
            .entry(*info.trait_key())
            .or_default()
            .record(info.self_ty());
    }
    (impls_of, counts)
}

/// Derives the canonical adapter impls of each dyn-facing trait.
fn derive_adapters<K>(
    impls: &BTreeMap<K, ImplInfo<K>>,
    siblings: &BTreeMap<K, SiblingMatch<K>>,
) -> BTreeMap<K, BTreeSet<K>>
where
    K: Ord + Copy,
{
    let mut adapters: BTreeMap<K, BTreeSet<K>> = BTreeMap::new();
    for (&impl_key, info) in impls {
        let Some(native_key) = siblings
            .get(info.trait_key())
            .and_then(SiblingMatch::unique)
        else {
            continue;
        };
        if info.self_ty().is_type_param_bounded_by(native_key) {
            adapters
                .entry(*info.trait_key())
                .or_default()
                .insert(impl_key);
        }
    }
    adapters
}

/// Derives the anomalies the sibling and reverse maps imply.
fn derive_anomalies<K>(
    siblings: &BTreeMap<K, SiblingMatch<K>>,
    native_of: &BTreeMap<K, BTreeSet<K>>,
) -> BTreeSet<FamilyAnomaly<K>>
where
    K: Ord + Copy,
{
    let mut anomalies = ambiguous_anomalies(siblings);
    anomalies.extend(shared_native_anomalies(native_of));
    anomalies
}

/// Collects one anomaly for each dyn-facing trait with several candidates.
fn ambiguous_anomalies<K>(siblings: &BTreeMap<K, SiblingMatch<K>>) -> BTreeSet<FamilyAnomaly<K>>
where
    K: Ord + Copy,
{
    siblings
        .iter()
        .filter_map(|(&dyn_trait, matched)| match matched {
            SiblingMatch::Ambiguous(candidates) => Some(FamilyAnomaly::AmbiguousNativeSibling {
                dyn_trait,
                candidates: candidates.clone(),
            }),
            SiblingMatch::Unique(_) => None,
        })
        .collect()
}

/// Collects one anomaly for each native trait serving several dyn traits.
fn shared_native_anomalies<K>(native_of: &BTreeMap<K, BTreeSet<K>>) -> BTreeSet<FamilyAnomaly<K>>
where
    K: Ord + Copy,
{
    native_of
        .iter()
        .filter(|(_, dyn_traits)| dyn_traits.len() > 1)
        .map(
            |(&native_trait, dyn_traits)| FamilyAnomaly::NativeSiblingSharedByMany {
                native_trait,
                dyn_traits: dyn_traits.clone(),
            },
        )
        .collect()
}
