//! Verus model for the paragraph I/O algebra.
//!
//! This sidecar establishes the sequence-level identities the paragraph
//! algebra relies on: identity, associativity, fold agreement with the
//! declarative specification, the backward construction, the slicer update
//! rule, and preservation of well-formedness. It models
//! `common/src/paragraph/summary.rs` and the executable specification
//! transcribed in `common/src/paragraph/tests/summary_properties.rs`; it does
//! not verify the compiled Rust, the HIR adapter, or rustc's
//! `ExprUseVisitor`. Those boundaries remain covered by the property suites and
//! the reviewed statement snapshot.
//!
//! Changing `followed_by` requires changing this proof and the property suite
//! together.
//!
//! The proof is split across modules so every file stays inside the
//! repository's 400-line budget: `paragraph_io_model` holds the facts and
//! specification, `paragraph_io_compose` the composition lemmas,
//! `paragraph_io_fold` the fold obligations, `paragraph_io_scoping` the
//! use-before-def obligation, and `paragraph_io_witnesses` the non-vacuity
//! lemmas. Run it with `./scripts/run-verus.sh paragraph`.

use vstd::prelude::*;

verus! {

mod paragraph_io_compose;
mod paragraph_io_fold;
mod paragraph_io_model;
mod paragraph_io_scoping;
mod paragraph_io_witnesses;

fn main() {
}

} // verus!
