//! The fact set a caller fills in, and the validation that turns it into an
//! index.
//!
//! Facts may arrive in any order — an HIR visitor can meet an impl before its
//! trait — so validation runs once, at `build_with`, after every fact is
//! known. The only errors are caller defects. A missing sibling, a misplaced
//! adapter, or an ambiguous `Native*` name is a state the future lints report,
//! so it must never make the build fail.

use std::collections::{BTreeMap, BTreeSet};

use super::{
    closure::dyn_required_closure,
    derive::derive_families,
    error::{FactKind, FamilyIndexError},
    facts::{AsyncMethodShape, BoxedFutureAliasInfo, ImplInfo, MethodKey, TraitInfo},
    index::AsyncTraitFamilyIndex,
    policy::FamilyNamingPolicy,
    shape::{AliasRef, ReturnShape},
};

/// A fact set assembled by a caller.
///
/// Facts are held in insertion order and sorted at build time, so the same set
/// of facts always builds the same index, whatever order it arrived in.
///
/// # Examples
///
/// ```
/// use whitaker_common::async_trait_hygiene::{AsyncTraitFamilyFacts, TraitInfo};
///
/// let mut facts: AsyncTraitFamilyFacts<u32, u32> = AsyncTraitFamilyFacts::new();
/// facts.add_trait(1, TraitInfo::new("Database", "crate::Database", 0, false));
/// facts.add_trait(2, TraitInfo::new("Store", "crate::Store", 0, false));
/// facts.add_supertrait(1, 2);
/// facts.add_dyn_use(1, 7);
///
/// let index = facts.build().expect("a well-formed fact set");
/// assert!(index.is_dyn_required(&1));
/// assert!(index.is_dyn_required(&2));
/// ```
#[derive(Clone, Debug)]
pub struct AsyncTraitFamilyFacts<K, S> {
    traits: Vec<(K, TraitInfo<K>)>,
    dyn_uses: Vec<(K, S)>,
    supertraits: Vec<(K, K)>,
    aliases: Vec<(K, BoxedFutureAliasInfo)>,
    methods: Vec<(MethodKey<K>, AsyncMethodShape<K, S>)>,
    impls: Vec<(K, ImplInfo<K>)>,
}

impl<K, S> AsyncTraitFamilyFacts<K, S> {
    /// Creates an empty fact set.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            traits: Vec::new(),
            dyn_uses: Vec::new(),
            supertraits: Vec::new(),
            aliases: Vec::new(),
            methods: Vec::new(),
            impls: Vec::new(),
        }
    }

    /// Records one trait.
    pub fn add_trait(&mut self, key: K, info: TraitInfo<K>) { self.traits.push((key, info)); }

    /// Records one `dyn Trait` use site.
    pub fn add_dyn_use(&mut self, trait_key: K, site: S) { self.dyn_uses.push((trait_key, site)); }

    /// Records one supertrait edge, from the declaring trait to its supertrait.
    pub fn add_supertrait(&mut self, trait_key: K, supertrait_key: K) {
        self.supertraits.push((trait_key, supertrait_key));
    }

    /// Records one boxed-future alias.
    pub fn add_boxed_future_alias(&mut self, key: K, info: BoxedFutureAliasInfo) {
        self.aliases.push((key, info));
    }

    /// Records one trait method's shape.
    pub fn add_method_shape(&mut self, key: MethodKey<K>, shape: AsyncMethodShape<K, S>) {
        self.methods.push((key, shape));
    }

    /// Records one impl.
    pub fn add_impl(&mut self, key: K, info: ImplInfo<K>) { self.impls.push((key, info)); }
}

impl<K, S> Default for AsyncTraitFamilyFacts<K, S> {
    fn default() -> Self { Self::new() }
}

impl<K, S> AsyncTraitFamilyFacts<K, S>
where
    K: Ord + Copy,
    S: Ord + Clone,
{
    /// Builds the index under the default naming policy.
    ///
    /// # Errors
    ///
    /// Returns a [`FamilyIndexError`] when the fact set is a caller defect.
    pub fn build(self) -> Result<AsyncTraitFamilyIndex<K, S>, FamilyIndexError<K>> {
        self.build_with(&FamilyNamingPolicy::default())
    }

    /// Builds the index under an explicit naming policy.
    ///
    /// # Errors
    ///
    /// Returns a [`FamilyIndexError`] when the fact set is a caller defect.
    pub fn build_with(
        self,
        policy: &FamilyNamingPolicy,
    ) -> Result<AsyncTraitFamilyIndex<K, S>, FamilyIndexError<K>> {
        let indexed = index_facts(&self)?;
        let derived = derive_families(&indexed.traits, &indexed.impls, policy);
        Ok(AsyncTraitFamilyIndex::assemble(
            indexed,
            derived,
            policy.clone(),
        ))
    }
}

/// A fact set sorted into maps, ready for derivation.
pub(crate) struct IndexedFacts<K, S> {
    pub(crate) traits: BTreeMap<K, TraitInfo<K>>,
    pub(crate) dyn_uses: BTreeMap<K, BTreeSet<S>>,
    pub(crate) supertraits: BTreeMap<K, BTreeSet<K>>,
    pub(crate) dyn_required: BTreeSet<K>,
    pub(crate) boxed_future_aliases: BTreeMap<K, BoxedFutureAliasInfo>,
    pub(crate) method_shapes: BTreeMap<MethodKey<K>, AsyncMethodShape<K, S>>,
    pub(crate) impls: BTreeMap<K, ImplInfo<K>>,
}

/// Validates a fact set and sorts it into maps.
fn index_facts<K, S>(
    facts: &AsyncTraitFamilyFacts<K, S>,
) -> Result<IndexedFacts<K, S>, FamilyIndexError<K>>
where
    K: Ord + Copy,
    S: Ord + Clone,
{
    reject_duplicate_keys(facts)?;
    let traits = collect_traits(facts);
    let impls = collect_impls(facts);
    let boxed_future_aliases = collect_aliases(facts);
    let method_shapes = collect_methods(facts);
    let supertraits = collect_supertraits(facts, &traits)?;
    let dyn_uses = collect_dyn_uses(facts, &traits)?;
    check_method_references(&method_shapes, &traits, &boxed_future_aliases)?;
    check_impl_references(&impls, &traits)?;
    let trait_keys: BTreeSet<K> = traits.keys().copied().collect();
    let roots: BTreeSet<K> = dyn_uses.keys().copied().collect();
    let dyn_required = dyn_required_closure(&trait_keys, &roots, &supertraits);
    Ok(IndexedFacts {
        traits,
        dyn_uses,
        supertraits,
        dyn_required,
        boxed_future_aliases,
        method_shapes,
        impls,
    })
}

/// Returns the least key recorded twice, as either kind or the same one.
fn reject_duplicate_keys<K, S>(
    facts: &AsyncTraitFamilyFacts<K, S>,
) -> Result<(), FamilyIndexError<K>>
where
    K: Ord + Copy,
{
    let mut keyed: Vec<(K, FactKind)> = Vec::new();
    keyed.extend(facts.traits.iter().map(|(key, _)| (*key, FactKind::Trait)));
    keyed.extend(facts.impls.iter().map(|(key, _)| (*key, FactKind::Impl)));
    keyed.extend(facts.aliases.iter().map(|(key, _)| (*key, FactKind::Alias)));
    keyed.extend(
        facts
            .methods
            .iter()
            .map(|(key, _)| (*key.method_key(), FactKind::Method)),
    );
    keyed.sort_unstable();
    let mut previous: Option<(K, FactKind)> = None;
    for &(key, kind) in &keyed {
        if let Some((seen_key, seen_kind)) = previous
            && seen_key == key
        {
            return Err(FamilyIndexError::DuplicateKey {
                key,
                first: seen_kind,
                second: kind,
            });
        }
        previous = Some((key, kind));
    }
    Ok(())
}

/// Sorts the recorded traits into a map.
fn collect_traits<K, S>(facts: &AsyncTraitFamilyFacts<K, S>) -> BTreeMap<K, TraitInfo<K>>
where
    K: Ord + Copy,
{
    facts
        .traits
        .iter()
        .map(|(key, info)| (*key, info.clone()))
        .collect()
}

/// Sorts the recorded impls into a map.
fn collect_impls<K, S>(facts: &AsyncTraitFamilyFacts<K, S>) -> BTreeMap<K, ImplInfo<K>>
where
    K: Ord + Copy,
{
    facts
        .impls
        .iter()
        .map(|(key, info)| (*key, info.clone()))
        .collect()
}

/// Sorts the recorded aliases into a map.
fn collect_aliases<K, S>(facts: &AsyncTraitFamilyFacts<K, S>) -> BTreeMap<K, BoxedFutureAliasInfo>
where
    K: Ord + Copy,
{
    facts
        .aliases
        .iter()
        .map(|(key, info)| (*key, info.clone()))
        .collect()
}

/// Sorts the recorded method shapes into a map.
fn collect_methods<K, S>(
    facts: &AsyncTraitFamilyFacts<K, S>,
) -> BTreeMap<MethodKey<K>, AsyncMethodShape<K, S>>
where
    K: Ord + Copy,
    S: Ord + Clone,
{
    facts
        .methods
        .iter()
        .map(|(key, shape)| (*key, shape.clone()))
        .collect()
}

/// Sorts supertrait edges into a map, rejecting unrecorded trait keys.
fn collect_supertraits<K, S>(
    facts: &AsyncTraitFamilyFacts<K, S>,
    traits: &BTreeMap<K, TraitInfo<K>>,
) -> Result<BTreeMap<K, BTreeSet<K>>, FamilyIndexError<K>>
where
    K: Ord + Copy,
{
    let mut supertraits: BTreeMap<K, BTreeSet<K>> = BTreeMap::new();
    for &(trait_key, supertrait_key) in &facts.supertraits {
        require_trait(traits, supertrait_key, FactKind::Supertrait)?;
        require_trait(traits, trait_key, FactKind::Supertrait)?;
        supertraits
            .entry(trait_key)
            .or_default()
            .insert(supertrait_key);
    }
    Ok(supertraits)
}

/// Sorts dyn uses into a map, rejecting unrecorded trait keys.
fn collect_dyn_uses<K, S>(
    facts: &AsyncTraitFamilyFacts<K, S>,
    traits: &BTreeMap<K, TraitInfo<K>>,
) -> Result<BTreeMap<K, BTreeSet<S>>, FamilyIndexError<K>>
where
    K: Ord + Copy,
    S: Ord + Clone,
{
    let mut dyn_uses: BTreeMap<K, BTreeSet<S>> = BTreeMap::new();
    for (trait_key, site) in &facts.dyn_uses {
        require_trait(traits, *trait_key, FactKind::DynUse)?;
        dyn_uses.entry(*trait_key).or_default().insert(site.clone());
    }
    Ok(dyn_uses)
}

/// Rejects method shapes that name an unrecorded trait or alias.
fn check_method_references<K, S>(
    methods: &BTreeMap<MethodKey<K>, AsyncMethodShape<K, S>>,
    traits: &BTreeMap<K, TraitInfo<K>>,
    aliases: &BTreeMap<K, BoxedFutureAliasInfo>,
) -> Result<(), FamilyIndexError<K>>
where
    K: Ord + Copy,
{
    for (key, shape) in methods {
        require_trait(traits, *key.trait_key(), FactKind::Method)?;
        if let ReturnShape::BoxedFutureAlias {
            alias: AliasRef::Local(alias_key),
            ..
        } = shape.return_shape()
            && !aliases.contains_key(alias_key)
        {
            return Err(FamilyIndexError::UnknownKey {
                key: *alias_key,
                expected: FactKind::Alias,
                referenced_by: FactKind::ReturnAlias,
            });
        }
    }
    Ok(())
}

/// Rejects impls that name an unrecorded trait.
fn check_impl_references<K>(
    impls: &BTreeMap<K, ImplInfo<K>>,
    traits: &BTreeMap<K, TraitInfo<K>>,
) -> Result<(), FamilyIndexError<K>>
where
    K: Ord + Copy,
{
    for info in impls.values() {
        require_trait(traits, *info.trait_key(), FactKind::Impl)?;
        let Some(bounds) = info.self_ty().type_param_bounds() else {
            continue;
        };
        for bound in bounds {
            require_trait(traits, *bound, FactKind::ImplBound)?;
        }
    }
    Ok(())
}

/// Requires that `key` names a recorded trait.
fn require_trait<K>(
    traits: &BTreeMap<K, TraitInfo<K>>,
    key: K,
    referenced_by: FactKind,
) -> Result<(), FamilyIndexError<K>>
where
    K: Ord + Copy,
{
    if traits.contains_key(&key) {
        Ok(())
    } else {
        Err(FamilyIndexError::UnknownKey {
            key,
            expected: FactKind::Trait,
            referenced_by,
        })
    }
}
