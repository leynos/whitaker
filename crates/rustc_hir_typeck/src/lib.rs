#![feature(rustc_private)]
#![recursion_limit = "512"]

//! Re-exports the nightly `rustc_hir_typeck` crate for lint scaffolding.
//!
//! The `single_binding_paragraph` lint uses `ExprUseVisitor` from this crate to
//! obtain mutation facts that already account for adjustments, overloaded
//! indexing, `ref mut` patterns, and closure captures. The proxy keeps the
//! unstable upstream dependency inside one workspace member, like the other
//! `rustc_*` shims.

extern crate rustc_driver;

extern crate rustc_hir_typeck as upstream;

pub use upstream::*;
