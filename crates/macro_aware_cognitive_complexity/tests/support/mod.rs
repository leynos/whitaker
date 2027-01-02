//! Shared plumbing for the macro-aware cognitive-complexity integration tests.
//!
//! The feature matrix builds this lint crate and runs it over generated
//! projects, so these helpers own nested Cargo invocation, fixture
//! configuration, and diagnostic parsing.
//!
//! [`cargo`] locates the workspace and stages the lint library, [`fixture`]
//! holds the fixture configuration, and [`run`] runs the lint and parses its
//! diagnostics.

pub(crate) mod cargo;
pub(crate) mod fixture;
pub(crate) mod run;
