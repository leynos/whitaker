//! Behaviour-driven coverage for the `brain_trait` policy.
//!
//! The scenarios in `tests/features/brain_trait.feature` trace to RM-6.3.3,
//! ADR 15 capture rule 3, and the design document's trait metric rules. Every
//! assertion runs against the real policy core with a recording fake for the
//! deep-capture port.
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

/// Verify that a mixed trait at both warning boundaries is warned.
#[scenario(path = "tests/features/brain_trait.feature", index = 0)]
fn scenario_mixed_warning(world: World) {
    // `rstest-bdd` binds the fixture through this argument; the step functions
    // perform the assertions.
    let _ = world;
}

/// Verify that a trait one method short is a silent near miss.
#[scenario(path = "tests/features/brain_trait.feature", index = 1)]
fn scenario_silent_near_miss(world: World) {
    // `rstest-bdd` binds the fixture through this argument; the step functions
    // perform the assertions.
    let _ = world;
}

/// Verify that thirty required methods escalate to deny.
#[scenario(path = "tests/features/brain_trait.feature", index = 2)]
fn scenario_thirty_required_deny(world: World) {
    // `rstest-bdd` binds the fixture through this argument; the step functions
    // perform the assertions.
    let _ = world;
}

/// Verify that thirty trivial default methods escalate with zero complexity.
#[scenario(path = "tests/features/brain_trait.feature", index = 3)]
fn scenario_thirty_trivial_defaults(world: World) {
    // `rstest-bdd` binds the fixture through this argument; the step functions
    // perform the assertions.
    let _ = world;
}

/// Verify that excluded paths and crate names are never captured.
#[scenario(path = "tests/features/brain_trait.feature", index = 4)]
fn scenario_exclusions(world: World) {
    // `rstest-bdd` binds the fixture through this argument; the step functions
    // perform the assertions.
    let _ = world;
}

/// Verify that advice is omitted above the method cap.
#[scenario(path = "tests/features/brain_trait.feature", index = 5)]
fn scenario_advice_omitted(world: World) {
    // `rstest-bdd` binds the fixture through this argument; the step functions
    // perform the assertions.
    let _ = world;
}

/// Verify that a zero advice cap disables advice.
#[scenario(path = "tests/features/brain_trait.feature", index = 6)]
fn scenario_advice_disabled(world: World) {
    // `rstest-bdd` binds the fixture through this argument; the step functions
    // perform the assertions.
    let _ = world;
}

/// Verify that findings are emitted in definition-path order.
#[scenario(path = "tests/features/brain_trait.feature", index = 7)]
fn scenario_definition_path_order(world: World) {
    // `rstest-bdd` binds the fixture through this argument; the step functions
    // perform the assertions.
    let _ = world;
}

/// Verify that generated items are excluded from every metric.
#[scenario(path = "tests/features/brain_trait.feature", index = 8)]
fn scenario_generated_items_excluded(world: World) {
    // `rstest-bdd` binds the fixture through this argument; the step functions
    // perform the assertions.
    let _ = world;
}
