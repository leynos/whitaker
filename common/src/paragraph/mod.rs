//! Compiler-free statement I/O facts and the paragraph algebra built on them.
//!
//! A *paragraph* is a contiguous range of statements in one block. This module
//! models, for every statement, which locals it introduces (`defs`), overwrites
//! whole without reading (`kills`), reads (`uses`), and modifies in place
//! (`muts`), together with the [`GuardSet`] of reasons the statement may not be
//! safe to move into a helper. [`ParagraphIo`] composes those facts over a
//! range of statements, which is the fact sheet the backward slicer and the
//! paragraph lints consume.
//!
//! The model is generic over the local-identifier type, so tests can use cheap
//! identifiers, the Verus sidecar in `verus/paragraph_io_summary.rs` can mirror
//! the same algebra, and the lint crate can instantiate it with
//! `rustc_hir::ItemLocalId`.
//!
//! # Reuse policy
//!
//! These types are an internal interface for paragraph lints. The permitted
//! call sites are the `single_binding_paragraph` lint driver (Lint B), the
//! `rstest_paragraph_should_be_fixture` driver (Lint C), and their tests. The
//! types are deliberately not re-exported at the crate root, so [`StmtForm`]
//! cannot be confused with `whitaker_common::rstest::StmtShape`.
//!
//! Changing [`ParagraphIo::followed_by`] requires changing the sidecar proof in
//! `verus/paragraph_io_summary.rs`.

mod guard;
mod stmt_io;
mod summary;

pub use guard::{GuardKind, GuardSet};
pub use stmt_io::{MutationKind, MutationKinds, StmtForm, StmtIo, StmtIoBuilder, StmtIoError};
pub use summary::ParagraphIo;

#[cfg(test)]
mod tests;
