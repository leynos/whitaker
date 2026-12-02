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
    pub(crate) method_shapes: BTreeMap<K, BTreeMap<K, AsyncMethodShape<K, S>>>,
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
    let traits = collect_keyed(&facts.traits);
    let impls = collect_keyed(&facts.impls);
    let boxed_future_aliases = collect_keyed(&facts.aliases);
    reject_unknown_references(facts, &traits, &boxed_future_aliases)?;
    let method_shapes = group_methods(facts);
    let supertraits = group_supertraits(facts);
    let dyn_uses = group_dyn_uses(facts);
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

/// Sorts keyed facts into a map, keeping the last value recorded for a key.
fn collect_keyed<K, V>(entries: &[(K, V)]) -> BTreeMap<K, V>
where
    K: Ord + Copy,
    V: Clone,
{
    entries
        .iter()
        .map(|(key, value)| (*key, value.clone()))
        .collect()
}

/// Groups supertrait edges by the declaring trait.
fn group_supertraits<K, S>(facts: &AsyncTraitFamilyFacts<K, S>) -> BTreeMap<K, BTreeSet<K>>
where
    K: Ord + Copy,
{
    let mut supertraits: BTreeMap<K, BTreeSet<K>> = BTreeMap::new();
    for &(trait_key, supertrait_key) in &facts.supertraits {
        supertraits
            .entry(trait_key)
            .or_default()
            .insert(supertrait_key);
    }
    supertraits
}

/// Groups dyn-use sites by the trait used behind `dyn`.
fn group_dyn_uses<K, S>(facts: &AsyncTraitFamilyFacts<K, S>) -> BTreeMap<K, BTreeSet<S>>
where
    K: Ord + Copy,
    S: Ord + Clone,
{
    let mut dyn_uses: BTreeMap<K, BTreeSet<S>> = BTreeMap::new();
    for (trait_key, site) in &facts.dyn_uses {
        dyn_uses.entry(*trait_key).or_default().insert(site.clone());
    }
    dyn_uses
}

/// Groups method shapes by trait, then by method item.
fn group_methods<K, S>(
    facts: &AsyncTraitFamilyFacts<K, S>,
) -> BTreeMap<K, BTreeMap<K, AsyncMethodShape<K, S>>>
where
    K: Ord + Copy,
    S: Ord + Clone,
{
    let mut grouped: BTreeMap<K, BTreeMap<K, AsyncMethodShape<K, S>>> = BTreeMap::new();
    for (key, shape) in &facts.methods {
        grouped
            .entry(*key.trait_key())
            .or_default()
            .insert(*key.method_key(), shape.clone());
    }
    grouped
}

/// Rejects every reference that does not resolve, reporting the least key.
///
/// Every candidate is collected before one is chosen, so the reported error
/// depends only on the fact set and never on the order its facts arrived in.
fn reject_unknown_references<K, S>(
    facts: &AsyncTraitFamilyFacts<K, S>,
    traits: &BTreeMap<K, TraitInfo<K>>,
    aliases: &BTreeMap<K, BoxedFutureAliasInfo>,
) -> Result<(), FamilyIndexError<K>>
where
    K: Ord + Copy,
{
    let mut missing: Vec<(K, FactKind, FactKind)> = Vec::new();
    for &(trait_key, supertrait_key) in &facts.supertraits {
        record_missing(&mut missing, traits, supertrait_key, FactKind::Supertrait);
        record_missing(&mut missing, traits, trait_key, FactKind::Supertrait);
    }
    for (trait_key, _) in &facts.dyn_uses {
        record_missing(&mut missing, traits, *trait_key, FactKind::DynUse);
    }
    for (key, shape) in &facts.methods {
        record_missing(&mut missing, traits, *key.trait_key(), FactKind::Method);
        record_missing_alias(&mut missing, aliases, shape.return_shape());
    }
    for info in facts.impls.iter().map(|(_, info)| info) {
        record_missing(&mut missing, traits, *info.trait_key(), FactKind::Impl);
        for bound in info.self_ty().type_param_bounds().into_iter().flatten() {
            record_missing(&mut missing, traits, *bound, FactKind::ImplBound);
        }
    }
    missing.sort_unstable();
    match missing.first() {
        None => Ok(()),
        Some(&(key, expected, referenced_by)) => Err(FamilyIndexError::UnknownKey {
            key,
            expected,
            referenced_by,
        }),
    }
}

/// Records `key` when it does not name a recorded trait.
fn record_missing<K>(
    missing: &mut Vec<(K, FactKind, FactKind)>,
    traits: &BTreeMap<K, TraitInfo<K>>,
    key: K,
    referenced_by: FactKind,
) where
    K: Ord + Copy,
{
    if !traits.contains_key(&key) {
        missing.push((key, FactKind::Trait, referenced_by));
    }
}

/// Records a local alias reference that does not name a recorded alias.
fn record_missing_alias<K>(
    missing: &mut Vec<(K, FactKind, FactKind)>,
    aliases: &BTreeMap<K, BoxedFutureAliasInfo>,
    shape: &ReturnShape<K>,
) where
    K: Ord + Copy,
{
    if let ReturnShape::BoxedFutureAlias {
        alias: AliasRef::Local(alias_key),
        ..
    } = shape
        && !aliases.contains_key(alias_key)
    {
        missing.push((*alias_key, FactKind::Alias, FactKind::ReturnAlias));
    }
}
