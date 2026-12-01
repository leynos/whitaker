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
    /// Returns the key of a module, allocating one on first use.
    ///
    /// Module keys start above the item keys so the two never collide.
    fn module_key(&self, module: &str) -> u32 {
        let mut modules = self.modules.borrow_mut();
        if let Some(key) = modules.get(module) {
            return *key;
        }
        let key = 10_000 + self.next_key.get();
        self.next_key.set(key - 9_999);
        modules.insert(module.to_owned(), key);
        key
    }

    /// Returns the key for a trait, allocating one on first use.
    fn key_of(&self, module: &str, name: &str) -> u32 {
        let mut keys = self.keys.borrow_mut();
        if let Some(key) = keys.get(&(module.to_owned(), name.to_owned())) {
            return *key;
        }
        let key = self.next_key.get() + 1;
        self.next_key.set(key);
        keys.insert((module.to_owned(), name.to_owned()), key);
        key
    }

    /// Returns the key of a trait that is only named, never recorded.
    fn declared_key(&self, name: &str) -> u32 {
        let mut keys = self.keys.borrow_mut();
        if let Some((_, key)) = keys.iter().find(|((_, trait_name), _)| trait_name == name) {
            return *key;
        }
        let key = self.next_key.get() + 1;
        self.next_key.set(key);
        keys.insert((String::from("unrecorded"), name.to_owned()), key);
        key
    }
}

#[allow_fixture_expansion_lints]
#[fixture]
fn world() -> FamilyWorld { FamilyWorld::default() }

#[given("a trait named {name} in module {module}")]
fn given_trait(world: &FamilyWorld, name: String, module: String) {
    let key = world.key_of(&module, &name);
    let parent = world.module_key(&module);
    world.facts.borrow_mut().add_trait(
        key,
        TraitInfo::new(
            name.clone(),
            format!("crate::{module}::{name}"),
            parent,
            false,
        ),
    );
}

#[given("{name} declares supertrait {super_name}")]
fn given_supertrait(world: &FamilyWorld, name: String, super_name: String) {
    let trait_key = world.declared_key(&name);
    let super_key = world.declared_key(&super_name);
    world
        .facts
        .borrow_mut()
        .add_supertrait(trait_key, super_key);
}

#[given("{name} is used as dyn at site {site}")]
fn given_dyn_use(world: &FamilyWorld, name: String, site: u32) {
    let key = world.declared_key(&name);
    world.facts.borrow_mut().add_dyn_use(key, site);
}

#[given("a blanket impl of {dyn_name} bounded by {native_name}")]
fn given_blanket_impl(world: &FamilyWorld, dyn_name: String, native_name: String) {
    let dyn_key = world.declared_key(&dyn_name);
    let native_key = world.declared_key(&native_name);
    let impl_key = world.key_of("impls", &format!("blanket_{dyn_name}"));
    world.facts.borrow_mut().add_impl(
        impl_key,
        ImplInfo::new(
            dyn_key,
            SelfTyKind::TypeParam {
                bounds: [native_key].into_iter().collect(),
            },
            format!("crate::adapter::{dyn_name}"),
            false,
        ),
    );
}

#[given("a concrete impl of {dyn_name} for {concrete}")]
fn given_concrete_impl(world: &FamilyWorld, dyn_name: String, concrete: String) {
    let dyn_key = world.declared_key(&dyn_name);
    let impl_key = world.key_of("impls", &format!("concrete_{concrete}"));
    world.facts.borrow_mut().add_impl(
        impl_key,
        ImplInfo::new(
            dyn_key,
            SelfTyKind::Concrete {
                path: format!("crate::{concrete}"),
            },
            format!("crate::impls::{concrete}"),
            false,
        ),
    );
}

#[given("cross-module siblings are allowed")]
fn given_cross_module(world: &FamilyWorld) {
    *world.policy.borrow_mut() = FamilyNamingPolicy::new("Native", true);
}

#[given("the key of {first} is also recorded as an impl of {second}")]
fn given_key_reused(world: &FamilyWorld, first: String, second: String) {
    let key = world.declared_key(&first);
    let implemented = world.declared_key(&second);
    world.facts.borrow_mut().add_impl(
        key,
        ImplInfo::new(implemented, SelfTyKind::Other, "crate::impls", false),
    );
}

#[given("no facts")]
fn given_no_facts(_world: &FamilyWorld) {}

#[when("the family index is built")]
fn when_built(world: &FamilyWorld) {
    let facts = world.facts.borrow().clone();
    let policy = world.policy.borrow().clone();
    *world.result.borrow_mut() = Some(facts.build_with(&policy));
}

/// Runs an assertion against a successfully built index.
fn with_index(
    world: &FamilyWorld,
    assert_fn: impl FnOnce(&AsyncTraitFamilyIndex<u32, u32>) -> Result<(), String>,
) -> Result<(), String> {
    let result = world.result.borrow();
    let outcome = result
        .as_ref()
        .ok_or_else(|| String::from("the index must be built before assertions"))?;
    match outcome {
        Ok(index) => assert_fn(index),
        Err(error) => Err(format!("expected a successful build, got {error:?}")),
    }
}

/// Runs an assertion against a rejected build.
fn with_error(
    world: &FamilyWorld,
    assert_fn: impl FnOnce(&FamilyIndexError<u32>) -> Result<(), String>,
) -> Result<(), String> {
    let result = world.result.borrow();
    let outcome = result
        .as_ref()
        .ok_or_else(|| String::from("the index must be built before assertions"))?;
    match outcome {
        Err(error) => assert_fn(error),
        Ok(_) => Err(String::from("expected the build to be rejected")),
    }
}

#[then("the build is rejected for the unknown key {name}")]
fn then_unknown_key(world: &FamilyWorld, name: String) -> Result<(), String> {
    let key = world.declared_key(&name);
    with_error(world, |error| match error {
        FamilyIndexError::UnknownKey { key: actual, .. } if *actual == key => Ok(()),
        other => Err(format!(
            "expected an unknown-key error for {key}, got {other:?}"
        )),
    })
}

#[then("the build is rejected for a duplicate key")]
fn then_duplicate_key(world: &FamilyWorld) -> Result<(), String> {
    with_error(world, |error| match error {
        FamilyIndexError::DuplicateKey { .. } => Ok(()),
        other => Err(format!("expected a duplicate-key error, got {other:?}")),
    })
}

#[then("{name} has dyn use sites {first} and {second}")]
fn then_dyn_use_sites(
    world: &FamilyWorld,
    name: String,
    first: u32,
    second: u32,
) -> Result<(), String> {
    with_index(world, |index| {
        let key = world.declared_key(&name);
        let sites: Vec<u32> = index.dyn_use_sites(&key).copied().collect();
        let expected = vec![first.min(second), first.max(second)];
        if sites == expected {
            Ok(())
        } else {
            Err(format!(
                "expected dyn use sites {expected:?}, got {sites:?}"
            ))
        }
    })
}

#[then("{name} is dyn-required")]
fn then_dyn_required(world: &FamilyWorld, name: String) -> Result<(), String> {
    with_index(world, |index| {
        let key = world.declared_key(&name);
        if index.is_dyn_required(&key) {
            Ok(())
        } else {
            Err(format!("expected {name} to be dyn-required"))
        }
    })
}

#[then("{name} is not dyn-required")]
fn then_not_dyn_required(world: &FamilyWorld, name: String) -> Result<(), String> {
    with_index(world, |index| {
        let key = world.declared_key(&name);
        if index.is_dyn_required(&key) {
            Err(format!("expected {name} not to be dyn-required"))
        } else {
            Ok(())
        }
    })
}

#[then("the native sibling of {dyn_name} is {native_name}")]
fn then_native_sibling(
    world: &FamilyWorld,
    dyn_name: String,
    native_name: String,
) -> Result<(), String> {
    with_index(world, |index| {
        let dyn_key = world.declared_key(&dyn_name);
        let native_key = world.declared_key(&native_name);
        match index.native_sibling_of(&dyn_key) {
            Some(SiblingMatch::Unique(matched)) if *matched == native_key => Ok(()),
            other => Err(format!("expected sibling {native_key}, got {other:?}")),
        }
    })
}

#[then("{name} has {count} blanket adapter")]
fn then_one_adapter(world: &FamilyWorld, name: String, count: usize) -> Result<(), String> {
    assert_adapter_count(world, &name, count)
}

#[then("{name} has {count} blanket adapters")]
fn then_many_adapters(world: &FamilyWorld, name: String, count: usize) -> Result<(), String> {
    assert_adapter_count(world, &name, count)
}

/// Checks how many blanket adapters a dyn-facing trait has.
fn assert_adapter_count(world: &FamilyWorld, name: &str, count: usize) -> Result<(), String> {
    with_index(world, |index| {
        let key = world.declared_key(name);
        let actual = index.adapters_of(&key).count();
        if actual == count {
            Ok(())
        } else {
            Err(format!("expected {count} adapters, got {actual}"))
        }
    })
}

#[then("{name} has {type_param} type-parameter impl and {concrete} concrete impl")]
fn then_impl_counts(
    world: &FamilyWorld,
    name: String,
    type_param: usize,
    concrete: usize,
) -> Result<(), String> {
    with_index(world, |index| {
        let key = world.declared_key(&name);
        let counts = index.impl_counts(&key);
        if counts.type_param() == type_param && counts.concrete() == concrete {
            Ok(())
        } else {
            Err(format!(
                "expected {type_param} type-parameter and {concrete} concrete impls, got {} and {}",
                counts.type_param(),
                counts.concrete()
            ))
        }
    })
}

#[then("{name} has no native sibling")]
fn then_no_sibling(world: &FamilyWorld, name: String) -> Result<(), String> {
    with_index(world, |index| {
        let key = world.declared_key(&name);
        if index.native_sibling_of(&key).is_none() {
            Ok(())
        } else {
            Err(format!("expected {name} to have no native sibling"))
        }
    })
}

#[then("the native sibling of {name} is ambiguous")]
fn then_ambiguous_sibling(world: &FamilyWorld, name: String) -> Result<(), String> {
    with_index(world, |index| {
        let key = world.declared_key(&name);
        match index.native_sibling_of(&key) {
            Some(SiblingMatch::Ambiguous(_)) => Ok(()),
            other => Err(format!("expected an ambiguous sibling, got {other:?}")),
        }
    })
}

#[then("an ambiguous-sibling anomaly is recorded for {name}")]
fn then_ambiguous_anomaly(world: &FamilyWorld, name: String) -> Result<(), String> {
    with_index(world, |index| {
        let key = world.declared_key(&name);
        let found = index.anomalies().any(|anomaly| {
            matches!(
                anomaly,
                whitaker_common::async_trait_hygiene::FamilyAnomaly::AmbiguousNativeSibling {
                    dyn_trait,
                    ..
                } if *dyn_trait == key
            )
        });
        if found {
            Ok(())
        } else {
            Err(format!("expected an ambiguous-sibling anomaly for {name}"))
        }
    })
}

#[then("no trait is dyn-required")]
fn then_none_required(world: &FamilyWorld) -> Result<(), String> {
    with_index(world, |index| {
        let required: Vec<u32> = index.dyn_required().copied().collect();
        if required.is_empty() {
            Ok(())
        } else {
            Err(format!("expected no dyn-required traits, got {required:?}"))
        }
    })
}

#[then("no anomaly is recorded")]
fn then_no_anomaly(world: &FamilyWorld) -> Result<(), String> {
    with_index(world, |index| {
        let anomalies: Vec<String> = index
            .anomalies()
            .map(|anomaly| format!("{anomaly:?}"))
            .collect();
        if anomalies.is_empty() {
            Ok(())
        } else {
            Err(format!("expected no anomalies, got {anomalies:?}"))
        }
    })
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
