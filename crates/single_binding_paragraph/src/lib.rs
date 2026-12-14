//! Dylint crate for the single-binding paragraph lint.
//!
//! Roadmap item 8.3.1 creates the crate and the statement I/O model it needs.
//! The pass is deliberately diagnostic-silent in this milestone: the backward
//! slice arrives in 8.3.2 and diagnostics in 8.3.3.
#![cfg_attr(feature = "dylint-driver", feature(rustc_private))]
#![cfg_attr(feature = "dylint-driver", feature(default_field_values))]

#[cfg(feature = "dylint-driver")]
mod driver;
#[cfg(feature = "dylint-driver")]
mod stmt_io;

// Re-export only the documented lint surface. `impl_late_lint!` also expands
// to the Dylint ABI entry point and lint-pass glue, which have no source
// location that could carry documentation; keeping them out of the public
// path satisfies `missing_docs` without suppressing it. The `no_mangle`
// symbol is still exported from the cdylib for standalone Dylint loading.
#[cfg(feature = "dylint-driver")]
pub use driver::{SINGLE_BINDING_PARAGRAPH, SingleBindingParagraph};
