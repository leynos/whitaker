//! `brain_type` lint: reports types that have accreted too much behaviour.
//!
//! A "brain type" is a nominal type whose methods, taken across every authored
//! `impl` block in the crate, are complex in aggregate, contain at least one
//! "brain method", and fall apart into unrelated groups. The diagnostic names
//! the measured values, explains why they matter, suggests a decomposition,
//! and points at the type's declaration.
//!
//! The crate is split so the arithmetic is testable without linking rustc:
//! [`policy`] holds the compiler-free configuration, gate, reportability,
//! ordering, advice and rendering rules. The rustc-backed driver sits behind
//! the `dylint-driver` feature, and the HIR walking it needs is shared through
//! `whitaker_lint_core`.
//!
//! See `docs/brain-trust-lints-design.md` and
//! `docs/adrs/adr-0015-brain-trust-lint-driver-interfaces.md` for the design
//! and the driver contract.

#![cfg_attr(feature = "dylint-driver", feature(rustc_private))]

pub mod policy;

#[cfg(feature = "dylint-driver")]
mod driver;
#[cfg(feature = "dylint-driver")]
pub use driver::{BRAIN_TYPE, BrainType};
