//! Verus model for applying sorted, disjoint byte-range edits to a body.
//!
//! This proof establishes sequence-level identities for the edit-plan kernel in
//! `spikes/rewrite-materialization/crates/spike_plan`. It does not verify the
//! production Rust `String` code, UTF-8 boundary checking, or the compiler
//! outcomes the fixture pipeline reads. Those remain covered by the `proptest`
//! oracles, the bounded exhaustive test, and the compiler-backed fixture runs.
//!
//! The correspondence to production is by source inspection and matching
//! structure, *not* a compiler-verified refinement: no linker or refinement
//! proof joins `spike_plan`'s implementation to these functions. The proof
//! therefore establishes the disjointness, application, and offset identities
//! for the model only; it does not establish that the production validator is
//! complete or that its error precedence matches the model.
//!
//! Three claims are proved:
//!
//! - `L-ADJACENT-IMPLIES-PAIRWISE`: checking adjacent pairs of a start-sorted
//!   edit list implies every earlier edit ends at or before every later one, so
//!   the kernel's adjacent-pair check is enough to establish disjointness.
//! - `L-FORWARD-EQUALS-SPEC`: the forward-cursor application, which the
//!   kernel's `apply_file` mirrors, equals the last-edit-first specification.
//! - `L-OFFSET-MAP`: every byte outside the edited ranges appears at its
//!   mapped output position, shifted by the accumulated displacement of the
//!   edits before it, which is what `untouched_bytes_preserved` checks.
//!
//! The model and lemmas live in submodules beside this file, split to keep
//! each file within the repository's file-size budget.

use vstd::prelude::*;

verus! {

#[path = "rewrite_edit_plan/model.rs"]
mod model;
#[path = "rewrite_edit_plan/disjoint.rs"]
mod disjoint;
#[path = "rewrite_edit_plan/wellformed.rs"]
mod wellformed;
#[path = "rewrite_edit_plan/forward.rs"]
mod forward;
#[path = "rewrite_edit_plan/offset.rs"]
mod offset;

fn main() {
}

} // verus!
