//! The edit-plan kernel: canonicalize, apply, and check a backend's raw plan.
//!
//! This crate owns the semantics ADR 0007 §Validation pipeline step 4 and
//! step 8 require, and nothing else. It is separate from `spike_contract` so
//! that a backend cannot sort or validate its own plan — doing so would hide
//! the emission-order nondeterminism pipeline step 5 exists to detect — and
//! separate from `spike_harness` so that 14.2.1 can lift it whole.
//!
//! The semantics, settled by `D4` in the plan's decision log:
//!
//! - application takes the source map and refuses a file whose digest differs from the one the
//!   canonical plan recorded;
//! - a canonical plan sorts files by path and each file's edits by `(start, end, replacement)`;
//! - a canonical file edit list is well formed when every range is in bounds and on character
//!   boundaries, no edit is a no-op, starts strictly increase, and each `end` is at or before the
//!   next `start`;
//! - two edits that share a start conflict even when one is zero-width;
//! - canonicalization never merges adjacent edits.
//!
//! The Verus model in `verus/rewrite_edit_plan.rs` states the same rules over
//! byte sequences. [`apply_canonical_plan`] deliberately mirrors that model's
//! `forward_apply` cursor, and the two are documented against each other.

mod apply;
mod canonical;
mod frame;
mod violation;

pub use apply::apply_canonical_plan;
pub use canonical::{
    CanonicalFileEdits,
    CanonicalPlan,
    canonicalize_plan,
    canonicalize_plan_against_sources,
    edit_range_set,
};
pub use frame::{FrameViolation, untouched_bytes_preserved};
pub use violation::PlanViolation;
