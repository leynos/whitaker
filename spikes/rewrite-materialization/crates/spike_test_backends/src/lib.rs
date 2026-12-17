//! Test-double backends that prove the harness rejects every fault.
//!
//! A harness built before either real backend exists can only be validated
//! against doubles. That makes the doubles part of this item's evidence rather
//! than scaffolding: each one either behaves faithfully or reproduces a
//! specific fault the real backends will later be judged on, and the
//! conformance suite asserts that the harness *catches* the faulty ones.
//!
//! The package depends on `spike_contract` only. It cannot reach the plan
//! kernel or the harness, so a double cannot sort or validate its own plan —
//! which would hide exactly the emission-order nondeterminism the determinism
//! gate exists to detect.
//!
//! Each double's name starts with `double-`, and [`all`] returns every one.

mod doubles;

pub use doubles::{ReplayPlan, all, with_replay, with_replay_named};
