//! Compiler-free capture core for the brain-trust lints.
//!
//! ADR 0015 capture rule 4 asks for one dispatch type owning all four sinks:
//! cognitive complexity, LCOM4 metadata, the decomposition profile, and foreign
//! reach. This module is that dispatch, and it compiles without `rustc_private`
//! so `make test` exercises it in the ordinary unit-test pass.
//!
//! The modules divide the work by responsibility:
//!
//! - [`events`] is the vocabulary: the charge an authored node produces, and the declaration a
//!   method starts from.
//! - [`sinks`] owns the four builders and applies one event at a time.
//! - [`nesting`] makes balanced nesting structural rather than conventional.
//!
//! Two lints share this core. `brain_type` (roadmap 6.2.4) scores whole types;
//! `brain_trait` (6.3.3) scores traits; the Sonar model (15.6.1) reuses the
//! event vocabulary so that a brain method's complexity equals the
//! function-level score.

pub mod events;
pub mod nesting;
pub mod sinks;

pub use events::{CcEvent, MethodDeclaration, QUESTION_MARK_CHARGE, question_mark_event};
pub use nesting::{HasSinks, NestingScope};
pub use sinks::{CapturedMethod, ForeignReference, MethodSinks};
