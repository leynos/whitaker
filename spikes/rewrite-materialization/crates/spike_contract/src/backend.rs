//! The port both candidate backends implement.
//!
//! The trait is deliberately tiny and object-safe. A backend sees an immutable
//! source map and an intent, and returns a raw plan or a typed error. It gets
//! no filesystem handle, no fixture services, and no harness state, so a
//! prototype can be scored on materialization alone — and a prototype cannot
//! quietly become a second harness.

use crate::{
    error::SpikeError,
    model::{SourceMap, SpikeIntent},
    plan::TextEditPlan,
};

/// One rewrite-materialization backend.
///
/// Implementors must not retain syntax nodes beyond the call: the contract
/// allows source by immutable reference and returns owned edits (ADR 0007
/// §Technical requirements). They must also be deterministic, because the
/// determinism gate compares raw plan bytes across fresh processes.
pub trait SpikeBackend {
    /// Return the backend's registry name.
    ///
    /// A test double's name starts with `double-`, which is how the report
    /// distinguishes a double from a real candidate.
    fn name(&self) -> &'static str;

    /// Materialize `intent` against `sources` without writing anything.
    ///
    /// # Errors
    ///
    /// Returns a [`SpikeError`] for any capture fault, unsupported recipe, or
    /// source shape the backend cannot materialize. Panicking is not an
    /// allowed failure mode: the process protocol reports an abnormal exit as
    /// an infrastructure fault, which fails the run rather than the fixture.
    fn materialize(
        &self,
        sources: &SourceMap,
        intent: &SpikeIntent,
    ) -> Result<TextEditPlan, SpikeError>;
}

/// Return whether `name` is a test double rather than a real candidate.
///
/// The convention lives here, next to the port, so the registry, the report,
/// and the tests cannot disagree about it.
#[must_use]
pub fn is_test_double(name: &str) -> bool { name.starts_with("double-") }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_double_prefixed_names_are_doubles() {
        assert!(is_test_double("double-replay"), "a double is recognized");
        assert!(
            !is_test_double("ast-grep"),
            "a real backend is not a double"
        );
        assert!(
            !is_test_double("ra-ap-syntax"),
            "a real backend is not a double"
        );
        assert!(
            !is_test_double("doubler"),
            "the prefix must include its separator"
        );
    }
}
