//! Whitaker installer library.
//!
//! This crate provides the core functionality for building, linking, and staging
//! Dylint lint libraries. It is used by the `whitaker-installer` CLI binary and
//! can be consumed programmatically for testing or custom installation workflows.
//!
//! # Modules
//!
//! - [`artefact`] - Artefact naming, manifest schema, and verification policy
//! - [`bootstrap`] - The installed Dylint bootstrap behind `whitaker-installer run`
//! - [`binstall_metadata`] - Cargo-binstall metadata constants and template expansion
//! - [`builder`] - Cargo build orchestration for lint crates
//! - [`cli`] - Command-line argument definitions
//! - [`clippy_snapshot`] - Verified Clippy history for Dylint driver builds
//! - [`crate_name`] - Semantic wrapper for lint crate names
//! - [`deps`] - Dylint tool dependency management
//! - [`dirs`] - Directory resolution abstraction for platform-specific paths
//! - [`error`] - Semantic error types with recovery hints
//! - [`git`] - Repository cloning and updating
//! - [`install_metrics`] - Local installer metrics persistence and summaries
//! - [`list`] - List command implementation
//! - [`list_output`] - Output formatting for lint listing
//! - [`output`] - Shell snippet generation for environment configuration
//! - [`pipeline`] - Build and staging pipeline orchestration
//! - [`prebuilt`] - Prebuilt artefact download and verification orchestrator
//! - [`prebuilt_path`] - Canonical prebuilt extraction path derivation
//! - [`release_binary`] - The executables the release workflow packages
//! - [`release_packaging`] - Release-binary archive packaging for distribution
//! - [`release_version`] - Validated, path-safe release versions
//! - [`resolution`] - Crate resolution and validation
//! - [`scanner`] - Lint scanner for discovering installed libraries
//! - [`stager`] - File staging with platform-specific naming conventions
//! - [`test_support`] - Hidden test-only hooks shared by installer behavioural and integration
//!   tests
//! - [`toolchain`] - Rust toolchain detection and validation
//! - [`version`] - Semantic crate version wrapper
//! - [`workspace`] - Workspace detection and path resolution
//! - [`wrapper`] - Wrapper script generation

pub mod artefact;
pub mod binstall_metadata;
pub mod bootstrap;
pub mod builder;
pub mod cli;
pub mod clippy_snapshot;
pub mod crate_name;

pub mod dependency_binaries;
pub mod deps;
pub mod dirs;
pub mod error;
pub mod git;
mod hex;
pub mod install_flow;
pub mod install_metrics;
/// Persists successful installation staging paths for root CLI forwarding.
pub mod installation_record;
pub mod list;
pub mod list_output;
/// Coordinates installer commands without parsing arguments or exiting.
pub mod orchestration;
pub mod output;
pub mod pipeline;
pub mod prebuilt;
pub mod prebuilt_path;
pub mod release_binary;
pub mod release_packaging;
pub mod release_version;
pub mod resolution;
pub mod scanner;
mod staged_suite;
pub mod stager;
mod suite_features;
/// Test-only hooks shared by installer behavioural and integration tests.
///
/// This module exposes helpers such as environment-variable test switches for
/// installer-only regression coverage. It is public for test crates, but
/// hidden from generated documentation because it is not part of the supported
/// runtime API.
#[doc(hidden)]
pub mod test_support;
pub mod toolchain;
pub mod version;
pub mod workspace;
pub mod wrapper;

#[cfg(test)]
mod archive_entry_type_tests;
#[cfg(test)]
mod dependency_packaging_tests;
#[cfg(test)]
mod install_metrics_tests;

/// Test utilities for stubbing command execution in integration tests.
///
/// This module is public to allow the binary crate's tests to import it,
/// but hidden from generated documentation as it is not part of the public API.
#[doc(hidden)]
pub mod test_utils;

pub mod dependency_packaging;
