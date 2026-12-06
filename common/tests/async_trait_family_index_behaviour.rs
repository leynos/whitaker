//! Behaviour-driven coverage for the async-trait family index.

use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
};

use rstest::fixture;
use rstest_bdd_macros::{given, scenario, then, when};
use whitaker_common::async_trait_hygiene::{
    AsyncTraitFamilyFacts,
    AsyncTraitFamilyIndex,
    FamilyAnomaly,
    FamilyIndexError,
    FamilyNamingPolicy,
    ImplInfo,
    SelfTyKind,
    SiblingMatch,
    TraitInfo,
};
use whitaker_test_macros::allow_fixture_expansion_lints;

/// The outcome of building the index within a scenario.
type BuildOutcome = Result<AsyncTraitFamilyIndex<u32, u32>, FamilyIndexError<u32>>;

/// The facts a scenario assembles, addressed by the names its steps use.
#[derive(Debug, Default)]
struct FamilyWorld {
    keys: RefCell<BTreeMap<(String, String), u32>>,
    modules: RefCell<BTreeMap<String, u32>>,
    next_key: Cell<u32>,
    facts: RefCell<AsyncTraitFamilyFacts<u32, u32>>,
    policy: RefCell<FamilyNamingPolicy>,
    result: RefCell<Option<BuildOutcome>>,
}

impl FamilyWorld {
    /// Returns the key a trait name denotes, allocating one on first use.
    ///
    /// A step that names only the trait reuses whichever module declared it;
    /// passing a module scopes the lookup to that module.
    fn key_for(&self, scope: Option<&str>, name: &str) -> u32 {
        let mut keys = self.keys.borrow_mut();
        let known = keys
            .iter()
            .find(|((seen_module, seen_name), _)| {
                seen_name == name && scope.is_none_or(|wanted| wanted == seen_module)
            })
            .map(|(_, key)| *key);
        if let Some(key) = known {
            return key;
        }
        let key = self.next_key.get() + 1;
        self.next_key.set(key);
        let owner = scope.unwrap_or("unrecorded");
        keys.insert((owner.to_owned(), name.to_owned()), key);
        key
    }

    /// Returns the parent key for a module, allocating one on first use.
    ///
    /// Module keys start well above the item keys so the two never collide.
    fn module_key(&self, module: &str) -> u32 {
        let mut modules = self.modules.borrow_mut();
        let known = modules.get(module).copied();
        if let Some(key) = known {
            return key;
        }
        let key = 10_000 + self.next_key.get();
        self.next_key.set(key - 9_999);
        modules.insert(module.to_owned(), key);
        key
    }

    /// Records a trait, with its module as parent.
    fn record_trait(&self, module: &str, name: &str) {
        let key = self.key_for(Some(module), name);
        let parent = self.module_key(module);
        let path = format!("crate::{module}::{name}");
        self.facts
            .borrow_mut()
            .add_trait(key, TraitInfo::new(name, path, parent, false));
    }

    /// Records a supertrait edge between two named traits.
    fn record_supertrait(&self, name: &str, super_name: &str) {
        let trait_key = self.key_for(None, name);
        let super_key = self.key_for(None, super_name);
        self.facts.borrow_mut().add_supertrait(trait_key, super_key);
    }

    /// Records a `dyn` use of a named trait.
    fn record_dyn_use(&self, name: &str, site: u32) {
        let key = self.key_for(None, name);
        self.facts.borrow_mut().add_dyn_use(key, site);
    }

    /// Records an impl of a named trait, keyed by a derived name.
    fn record_impl(&self, dyn_name: &str, impl_name: &str, self_ty: SelfTyKind<u32>) {
        let trait_key = self.key_for(None, dyn_name);
        let impl_key = self.key_for(None, impl_name);
        let path = format!("crate::impls::{dyn_name}");
        self.facts
            .borrow_mut()
            .add_impl(impl_key, ImplInfo::new(trait_key, self_ty, path, false));
    }

    /// Builds the index with the world's policy.
    fn build(&self) {
        let facts = self.facts.borrow().clone();
        let policy = self.policy.borrow().clone();
        *self.result.borrow_mut() = Some(facts.build_with(&policy));
    }

    /// Returns the built index, or the reason none is available.
    fn index(&self) -> Result<AsyncTraitFamilyIndex<u32, u32>, String> {
        match self.result.borrow().as_ref() {
            None => Err(String::from("the index must be built before assertions")),
            Some(Ok(index)) => Ok(index.clone()),
            Some(Err(error)) => Err(format!("expected a successful build, got {error:?}")),
        }
    }

    /// Returns the build error, or the reason none is available.
    fn error(&self) -> Result<FamilyIndexError<u32>, String> {
        match self.result.borrow().as_ref() {
            None => Err(String::from("the index must be built before assertions")),
            Some(Err(error)) => Ok(error.clone()),
            Some(Ok(_)) => Err(String::from("expected the build to be rejected")),
        }
    }
}

#[allow_fixture_expansion_lints]
#[fixture]
fn world() -> FamilyWorld { FamilyWorld::default() }

/// Fails unless `condition` holds, reporting `message`.
fn require(condition: bool, message: String) -> Result<(), String> {
    condition.then_some(()).ok_or(message)
}

#[given("a trait named {name} in module {module}")]
fn given_trait(world: &FamilyWorld, name: String, module: String) {
    world.record_trait(&module, &name);
}

#[given("{name} declares supertrait {super_name}")]
fn given_supertrait(world: &FamilyWorld, name: String, super_name: String) {
    world.record_supertrait(&name, &super_name);
}

#[given("{name} is used as dyn at site {site}")]
fn given_dyn_use(world: &FamilyWorld, name: String, site: u32) {
    world.record_dyn_use(&name, site);
}

#[given("a blanket impl of {dyn_name} bounded by {native_name}")]
fn given_blanket_impl(world: &FamilyWorld, dyn_name: String, native_name: String) {
    let native_key = world.key_for(None, &native_name);
    let bounds = [native_key].into_iter().collect();
    world.record_impl(
        &dyn_name,
        &format!("blanket_{dyn_name}"),
        SelfTyKind::TypeParam { bounds },
    );
}

#[given("a concrete impl of {dyn_name} for {concrete}")]
fn given_concrete_impl(world: &FamilyWorld, dyn_name: String, concrete: String) {
    let self_ty = SelfTyKind::Concrete {
        path: format!("crate::{concrete}"),
    };
    world.record_impl(&dyn_name, &concrete, self_ty);
}

#[given("cross-module siblings are allowed")]
fn given_cross_module(world: &FamilyWorld) {
    *world.policy.borrow_mut() = FamilyNamingPolicy::new("Native", true);
}

#[given("the key of {first} is also recorded as an impl of {second}")]
fn given_key_reused(world: &FamilyWorld, first: String, second: String) {
    let key = world.key_for(None, &first);
    let implemented = world.key_for(None, &second);
    let info = ImplInfo::new(implemented, SelfTyKind::Other, "crate::impls", false);
    world.facts.borrow_mut().add_impl(key, info);
}

#[given("no facts")]
fn given_no_facts(_world: &FamilyWorld) {}

#[when("the family index is built")]
fn when_built(world: &FamilyWorld) { world.build(); }

#[then("the build is rejected for the unknown key {name}")]
fn then_unknown_key(world: &FamilyWorld, name: String) -> Result<(), String> {
    let key = world.key_for(None, &name);
    let error = world.error()?;
    let rejected =
        matches!(error, FamilyIndexError::UnknownKey { key: actual, .. } if actual == key);
    require(rejected, format!("expected an unknown-key error for {key}"))
}

#[then("the build is rejected for a duplicate key")]
fn then_duplicate_key(world: &FamilyWorld) -> Result<(), String> {
    let rejected = matches!(world.error()?, FamilyIndexError::DuplicateKey { .. });
    require(rejected, String::from("expected a duplicate-key error"))
}

#[then("{name} has dyn use sites {first} and {second}")]
fn then_dyn_use_sites(
    world: &FamilyWorld,
    name: String,
    first: u32,
    second: u32,
) -> Result<(), String> {
    let key = world.key_for(None, &name);
    let sites: Vec<u32> = world.index()?.dyn_use_sites(&key).copied().collect();
    let expected = vec![first.min(second), first.max(second)];
    require(
        sites == expected,
        format!("expected sites {expected:?}, got {sites:?}"),
    )
}

#[then("{name} is dyn-required")]
fn then_dyn_required(world: &FamilyWorld, name: String) -> Result<(), String> {
    let key = world.key_for(None, &name);
    let required = world.index()?.is_dyn_required(&key);
    require(required, format!("expected {name} to be dyn-required"))
}

#[then("{name} is not dyn-required")]
fn then_not_dyn_required(world: &FamilyWorld, name: String) -> Result<(), String> {
    let key = world.key_for(None, &name);
    let required = world.index()?.is_dyn_required(&key);
    require(!required, format!("expected {name} not to be dyn-required"))
}

#[then("the native sibling of {dyn_name} is {native_name}")]
fn then_native_sibling(
    world: &FamilyWorld,
    dyn_name: String,
    native_name: String,
) -> Result<(), String> {
    let dyn_key = world.key_for(None, &dyn_name);
    let native_key = world.key_for(None, &native_name);
    let matched = world.index()?.native_sibling_of(&dyn_key).cloned();
    require(
        matched == Some(SiblingMatch::Unique(native_key)),
        format!("expected sibling {native_key}, got {matched:?}"),
    )
}

#[then("{name} has {count} blanket adapter")]
fn then_one_adapter(world: &FamilyWorld, name: String, count: usize) -> Result<(), String> {
    then_adapter_count(world, &name, count)
}

#[then("{name} has {count} blanket adapters")]
fn then_many_adapters(world: &FamilyWorld, name: String, count: usize) -> Result<(), String> {
    then_adapter_count(world, &name, count)
}

/// Checks how many blanket adapters a dyn-facing trait has.
fn then_adapter_count(world: &FamilyWorld, name: &str, count: usize) -> Result<(), String> {
    let key = world.key_for(None, name);
    let actual = world.index()?.adapters_of(&key).count();
    require(
        actual == count,
        format!("expected {count} adapters, got {actual}"),
    )
}

#[then("{name} has {type_param} type-parameter impl and {concrete} concrete impl")]
fn then_impl_counts(
    world: &FamilyWorld,
    name: String,
    type_param: usize,
    concrete: usize,
) -> Result<(), String> {
    let key = world.key_for(None, &name);
    let counts = world.index()?.impl_counts(&key);
    let matched = counts.type_param() == type_param && counts.concrete() == concrete;
    require(
        matched,
        format!("expected {type_param} and {concrete} impls, got {counts:?}"),
    )
}

#[then("{name} has no native sibling")]
fn then_no_sibling(world: &FamilyWorld, name: String) -> Result<(), String> {
    let key = world.key_for(None, &name);
    let matched = world.index()?.native_sibling_of(&key).cloned();
    require(
        matched.is_none(),
        format!("expected no sibling, got {matched:?}"),
    )
}

#[then("the native sibling of {name} is ambiguous")]
fn then_ambiguous_sibling(world: &FamilyWorld, name: String) -> Result<(), String> {
    let key = world.key_for(None, &name);
    let matched = world.index()?.native_sibling_of(&key).cloned();
    let ambiguous = matches!(matched, Some(SiblingMatch::Ambiguous(_)));
    require(
        ambiguous,
        format!("expected an ambiguous sibling, got {matched:?}"),
    )
}

#[then("an ambiguous-sibling anomaly is recorded for {name}")]
fn then_ambiguous_anomaly(world: &FamilyWorld, name: String) -> Result<(), String> {
    let key = world.key_for(None, &name);
    let index = world.index()?;
    let found = index.anomalies().any(|anomaly| {
        matches!(
            anomaly,
            FamilyAnomaly::AmbiguousNativeSibling { dyn_trait, .. } if *dyn_trait == key
        )
    });
    require(
        found,
        format!("expected an ambiguous-sibling anomaly for {name}"),
    )
}

#[then("no trait is dyn-required")]
fn then_none_required(world: &FamilyWorld) -> Result<(), String> {
    let required: Vec<u32> = world.index()?.dyn_required().copied().collect();
    require(
        required.is_empty(),
        format!("expected none, got {required:?}"),
    )
}

#[then("no anomaly is recorded")]
fn then_no_anomaly(world: &FamilyWorld) -> Result<(), String> {
    let anomalies: Vec<String> = world
        .index()?
        .anomalies()
        .map(|anomaly| format!("{anomaly:?}"))
        .collect();
    require(
        anomalies.is_empty(),
        format!("expected no anomalies, got {anomalies:?}"),
    )
}

// Scenario indices must match declaration order in
// `tests/features/async_trait_family_index.feature`.

#[scenario(path = "tests/features/async_trait_family_index.feature", index = 0)]
fn scenario_unknown_supertrait(world: FamilyWorld) { let _ = world; }

#[scenario(path = "tests/features/async_trait_family_index.feature", index = 1)]
fn scenario_duplicate_key(world: FamilyWorld) { let _ = world; }

#[scenario(path = "tests/features/async_trait_family_index.feature", index = 2)]
fn scenario_dyn_use_sites(world: FamilyWorld) { let _ = world; }

#[scenario(path = "tests/features/async_trait_family_index.feature", index = 3)]
fn scenario_supertraits_required(world: FamilyWorld) { let _ = world; }

#[scenario(path = "tests/features/async_trait_family_index.feature", index = 4)]
fn scenario_transitive_supertraits(world: FamilyWorld) { let _ = world; }

#[scenario(path = "tests/features/async_trait_family_index.feature", index = 5)]
fn scenario_unused_trait(world: FamilyWorld) { let _ = world; }

#[scenario(path = "tests/features/async_trait_family_index.feature", index = 6)]
fn scenario_complete_family(world: FamilyWorld) { let _ = world; }

#[scenario(path = "tests/features/async_trait_family_index.feature", index = 7)]
fn scenario_cross_module_default(world: FamilyWorld) { let _ = world; }

#[scenario(path = "tests/features/async_trait_family_index.feature", index = 8)]
fn scenario_ambiguous_sibling(world: FamilyWorld) { let _ = world; }

#[scenario(path = "tests/features/async_trait_family_index.feature", index = 9)]
fn scenario_empty_index(world: FamilyWorld) { let _ = world; }
