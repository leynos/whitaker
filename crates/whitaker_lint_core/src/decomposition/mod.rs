//! Compiler-free helpers shared by decomposition-driven lints.
//!
//! `brain_type` (roadmap 6.2.4) and `brain_trait` (6.3.3) both feed the shipped
//! decomposition advice. Two inputs to that advice are expressed without any
//! `rustc` type so both lints can share them: the shape a written type
//! annotation lowers to, and the external domain a crate-anchored path belongs
//! to. The HIR adapters that produce these values live behind `dylint-driver`
//! in `hir::written_type` and `hir::method_body`.
//!
//! Permitted consumers are the brain-trust lints and the Sonar model; nothing
//! here may acquire a `rustc` dependency.

pub mod domain;
pub mod type_shape;

pub use domain::domain_of;
pub use type_shape::{TypeShape, flatten};
