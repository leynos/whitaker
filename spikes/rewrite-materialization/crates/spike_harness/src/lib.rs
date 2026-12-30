//! The shared harness for the ADR 0007 rewrite-materialization spike.
//!
//! ADR 0007 §Shared spike interface gives the harness every duty that must
//! behave identically for both candidate backends: fixture snapshot integrity,
//! a bounded process runner, compile-outcome classification, determinism
//! comparison, and report serialization. Keeping those here — and not in a
//! backend — is what makes the comparative evidence comparable.
//!
//! The crate is a library with the backend injected, so a test can substitute
//! a fake process runner or a fake compiler executor and exercise the logic
//! that would otherwise need a real compiler.
//!
//! It contains no fixture-specific code. Every fixture fact arrives through a
//! manifest or a file.

pub mod compiler;
pub mod determinism;
pub mod diff;
pub mod fixture;
pub mod fixture_run;
pub mod pipeline;
pub mod process;
pub mod profile;
pub mod report;
pub mod spike_error;

pub use spike_error::HarnessError;
