//! The compiler-free decisions of the macro-aware complexity lint.
//!
//! The score is the Sonar cognitive complexity that
//! `whitaker_lint_core::hir::sonar_walk` charges. One question is left to this
//! lint and answered here without linking rustc: whether a node is a second
//! copy of one already charged.

mod ledger;
#[cfg(test)]
mod tests;

pub use ledger::{ChargeLedger, Claim, Construct, Site};
/// Re-exported so that a caller names the same type the ledger was built with.
pub use whitaker_common::node_origin::NodeOrigin;
