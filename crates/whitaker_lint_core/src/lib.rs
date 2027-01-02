//! Shared configuration and helpers for Whitaker Dylint lint crates.
#![cfg_attr(feature = "dylint-driver", feature(rustc_private))]

// Link against `rustc_driver` only when consumers need the dylint driver runtime.
// Unit tests of this crate should not pull the compiler driver to avoid the
// duplicated `std`/`core` link errors seen during all-features test runs.
#[cfg(feature = "dylint-driver")]
extern crate rustc_data_structures;
#[cfg(all(feature = "dylint-driver", not(test)))]
extern crate rustc_driver;
// `thin_vec` backs the `cfg_trace` test fixtures; rustc's own tests use the
// same shape. It is a sysroot crate available through `rustc_private`.
#[cfg(all(feature = "dylint-driver", test))]
extern crate thin_vec;

#[cfg(feature = "dylint-driver")]
pub mod async_trait_hygiene;
pub mod brain_trust;
pub mod config;
pub mod decomposition;
#[cfg(feature = "dylint-driver")]
pub mod hir;
pub mod lints;
pub mod path_exclusion;
#[cfg(feature = "dylint-driver")]
pub mod reporting;
pub mod testing;

#[cfg(feature = "dylint-driver")]
pub use async_trait_hygiene::{HirAsyncTraitFamilyFacts, HirAsyncTraitFamilyIndex, LocalItemKey};
pub use config::{ModuleMaxLinesConfig, SharedConfig};
#[cfg(feature = "dylint-driver")]
pub use hir::{
    module_body_span,
    module_header_span,
    node_origin::{is_generated, node_origin},
    recover_user_editable_hir_span,
    span_recovery_frames,
};
pub use lints::{LintCrateTemplate, TemplateError, TemplateFiles};
#[cfg(feature = "dylint-driver")]
pub use reporting::report_internal_warning;

/// Returns a greeting for the library.
#[must_use]
pub const fn greet() -> &'static str { "Hello from Whitaker!" }
