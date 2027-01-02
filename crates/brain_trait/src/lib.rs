//! `brain_trait` lint: reports traits whose interface and default methods ask
//! too much of implementors.
//!
//! A "brain trait" asks implementors to supply many methods, or combines a wide
//! method interface with complex default implementations. The diagnostic names
//! the measured values, explains why they matter, suggests a decomposition
//! into focused sub-traits, and points at the trait's declaration.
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
