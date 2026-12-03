//! Unit, property, and oracle tests for the async-trait family index.
//!
//! The production kernel is checked against an independent fixpoint oracle:
//! exhaustively for every graph with at most three nodes, and by property for
//! larger graphs. The index is checked for read-back fidelity, for the caller
//! defects it must reject, and for order independence.

mod build_cases;
mod build_props;
mod build_readback;
mod closure_cases;
mod closure_props;
mod derive_cases;
mod derive_props;
mod index_queries;
mod support;
