//! Compiler-free policy core for the `brain_trait` lint.
//!
//! Everything here compiles and tests without `rustc_private`, so `make test`
//! exercises it in an ordinary unit-test pass. The modules divide the policy
//! by decision:
//!
//! - [`config`] turns a `[brain_trait]` table into validated settings.
//! - [`gate`] decides, from the trait's method count alone, whether a subject is worth the deep
//!   capture phase two would cost.
//! - [`report`] decides reportability and selects escalation conditions.
//! - [`accumulator`] collects phase-one records and finalizes them in a deterministic order.
//! - [`port`] is the driven port phase two implements.
//! - [`advice`] applies the method cap and clusters a reportable subject.
//! - [`finding`], [`order`] and [`mod@render`] carry the data the driver and the diagnostic need.

pub mod accumulator;
pub mod advice;
pub mod config;
pub mod finding;
pub mod gate;
pub mod order;
pub mod port;
pub mod render;
pub mod report;

pub use accumulator::{FinalizedFindings, SubjectAccumulator};
pub use advice::{Advice, Cluster, ShippedCluster, advice_for};
pub use config::{BrainTraitConfig, BrainTraitSettings};
pub use finding::{BrainTraitFinding, FindingParts};
pub use gate::{GateInputs, admits};
pub use order::{OrderKey, SourcePosition};
pub use port::{CapturedMethod, DeepCapture, ItemKind, PhaseOneItem};
pub use render::{LINT_NAME, MESSAGE_KEY, RenderedDiagnostic, advice_note_for, render};
pub use report::{Escalation, escalations, reportability};

#[cfg(test)]
#[path = "tests/semantics.rs"]
mod semantics_tests;
