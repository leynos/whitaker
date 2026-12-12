//! Compiler-free policy core for the `brain_type` lint.
//!
//! Everything here compiles and tests without `rustc_private`, so `make test`
//! exercises it in an ordinary unit-test pass. The modules divide the policy
//! by decision:
//!
//! - [`config`] turns a `[brain_type]` table into validated settings.
//! - [`gate`] decides, from phase-one scalars alone, whether a subject is worth the deep capture
//!   phase two would cost.
//! - [`report`] decides reportability and selects escalation conditions.
//! - [`accumulator`] collects phase-one records and finalizes them in a deterministic order.
//! - [`port`] is the driven port phase two implements.
//! - [`advice`] applies the method cap and clusters a reportable subject.
//! - [`finding`], [`order`], [`domain`], [`type_shape`] and [`mod@render`] carry the data the
//!   driver and the diagnostic need.

pub mod accumulator;
pub mod advice;
pub mod config;
pub mod domain;
pub mod finding;
pub mod gate;
pub mod order;
pub mod port;
pub mod render;
pub mod report;
pub mod type_shape;

pub use accumulator::{FinalizedFindings, SubjectAccumulator};
pub use advice::{Advice, Cluster, ShippedCluster, advice_for};
pub use config::{BrainTypeConfig, BrainTypeSettings};
pub use domain::domain_of;
pub use finding::{BrainTypeFinding, FindingParts};
pub use gate::{GateInputs, admits};
pub use order::{OrderKey, SourcePosition};
pub use port::{CapturedMethod, DeepCapture, PhaseOneMethod};
pub use render::{LINT_NAME, MESSAGE_KEY, RenderedDiagnostic, advice_note_for, render};
pub use report::{Escalation, escalations, reportability};
pub use type_shape::{TypeShape, flatten};
