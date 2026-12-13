//! Behaviour-driven coverage for the `brain_type` policy.
//!
//! The scenarios in `tests/features/brain_type_policy.feature` trace to
//! RM-6.2.4, ADR 15 capture rules 3 and 8, ADR 15 lifecycle rules 2 and 3, the
//! design document's rule set, and Decision 3. Every assertion runs against the
//! real policy core with a recording fake for the deep-capture port.
//!
//! The world and step definitions live in the sibling `support` module so each
//! file stays within the repository's size limit.
#![cfg_attr(feature = "dylint-driver", feature(rustc_private))]

// When the lint crate is built with `dylint-driver` enabled (for example, under
// `cargo test --all-features`), this test crate must opt into `rustc_private`
// so the transitive `rustc_*` dependencies can link successfully.
#[cfg(feature = "dylint-driver")]
extern crate rustc_driver;

mod support;

use rstest::fixture;
use rstest_bdd_macros::scenario;
use support::world::World;

/// Create the default behaviour-test world.
///
/// The fixture lives here rather than in `support::world` because a module and
/// a fixture cannot share the name `world`: the `#[scenario]` macro resolves
/// the parameter name to the fixture, and a module of that name shadows it.
#[whitaker_test_macros::allow_fixture_expansion_lints]
#[fixture]
fn world() -> World { World::default() }

/// Verify that a warned complex type names its measured values.
#[scenario(path = "tests/features/brain_type_policy.feature", index = 0)]
fn scenario_warned_parser(world: World) {
    // `rstest-bdd` binds the fixture through this argument; the step functions
    // perform the assertions.
    let _ = world;
}

/// Verify that WMC alone escalates.
#[scenario(path = "tests/features/brain_type_policy.feature", index = 1)]
fn scenario_weighted_complexity_escalates(world: World) {
    // `rstest-bdd` binds the fixture through this argument; the step functions
    // perform the assertions.
    let _ = world;
}

/// Verify that LCOM4 alone does not report.
#[scenario(path = "tests/features/brain_type_policy.feature", index = 2)]
fn scenario_low_cohesion_alone(world: World) {
    // `rstest-bdd` binds the fixture through this argument; the step functions
    // perform the assertions.
    let _ = world;
}

/// Verify that a cohesive complex type is not reported.
#[scenario(path = "tests/features/brain_type_policy.feature", index = 3)]
fn scenario_cohesive_complex_type(world: World) {
    // `rstest-bdd` binds the fixture through this argument; the step functions
    // perform the assertions.
    let _ = world;
}

/// Verify that a type with no methods is not analysed.
#[scenario(path = "tests/features/brain_type_policy.feature", index = 4)]
fn scenario_no_methods(world: World) {
    // `rstest-bdd` binds the fixture through this argument; the step functions
    // perform the assertions.
    let _ = world;
}

/// Verify that a zero deny threshold admits a method-less type.
#[scenario(path = "tests/features/brain_type_policy.feature", index = 5)]
fn scenario_zero_deny_threshold(world: World) {
    // `rstest-bdd` binds the fixture through this argument; the step functions
    // perform the assertions.
    let _ = world;
}

/// Verify that advice is omitted above the cap.
#[scenario(path = "tests/features/brain_type_policy.feature", index = 6)]
fn scenario_advice_omitted(world: World) {
    // `rstest-bdd` binds the fixture through this argument; the step functions
    // perform the assertions.
    let _ = world;
}

/// Verify that a zero cap disables advice.
#[scenario(path = "tests/features/brain_type_policy.feature", index = 7)]
fn scenario_advice_disabled(world: World) {
    // `rstest-bdd` binds the fixture through this argument; the step functions
    // perform the assertions.
    let _ = world;
}

/// Verify that findings are emitted in definition-path order.
#[scenario(path = "tests/features/brain_type_policy.feature", index = 8)]
fn scenario_definition_path_order(world: World) {
    // `rstest-bdd` binds the fixture through this argument; the step functions
    // perform the assertions.
    let _ = world;
}
