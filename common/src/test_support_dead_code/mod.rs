//! Pure policy kernels for the `test_support_dead_code` lint.
//!
//! The lint reports dead-code suppressions that govern integration-test
//! support modules. Its three decisions are pure functions, kept here so the
//! compiler adapter in `crates/test_support_dead_code` stays thin and so the
//! finite decision tables can be enumerated without linking rustc:
//!
//! - [`suppression`]: whether a lint-level attribute suppresses dead code, and how specifically.
//! - [`layout`]: whether a crate root is an integration-test crate.
//! - [`decision`]: whether an attribute should be reported, given its suppression, placement, and
//!   provenance.
//!
//! Scope and reuse policy: these modules own only those three decisions. They
//! must not read files, touch the environment, or depend on any `rustc_*`
//! crate. The adapter owns AST traversal and provenance; the lexical path
//! normalization they use is [`crate::lexical_path`]. This module is named
//! for the feature and is distinct from [`crate::test_support`], the UI-test
//! helpers.

pub mod decision;
pub mod layout;
pub mod suppression;
