//! Decomposition advice for a reportable trait.
//!
//! Clustering is quadratic in edges and runs label propagation for up to `2n`
//! passes, so it is computed only for a trait that will actually be reported,
//! and only while the method count stays under the configured cap (D-8).
//!
//! The [`Cluster`] seam exists so a test can count invocations and prove that
//! clustering never runs for an unreportable subject or above the cap.

use whitaker_common::decomposition_advice::{
    DecompositionContext,
    DecompositionError,
    DecompositionSuggestion,
    MethodProfile,
    SubjectKind,
    suggest_decomposition,
};

/// The decomposition advice attached to a finding.
///
/// # Examples
///
/// ```
/// use brain_trait::policy::Advice;
///
/// assert_eq!(
///     Advice::Disabled,
///     Advice::Disabled,
///     "a disabled advice value equals itself"
/// );
/// assert_ne!(
///     Advice::Disabled,
///     Advice::OmittedTooManyMethods { methods: 4, cap: 3 },
///     "disabling advice differs from omitting it over the cap"
/// );
/// ```
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Advice {
    /// Clustering ran; these are its suggestions, possibly none.
    Suggestions(Vec<DecompositionSuggestion>),
    /// The trait has more methods than the cap allows, so advice was skipped.
    OmittedTooManyMethods {
        /// The trait's method count.
        methods: usize,
        /// The configured `max_methods_for_advice`.
        cap: usize,
    },
    /// Clustering was attempted and the analysis rejected its own input.
    Unavailable(DecompositionError),
    /// A zero cap disables advice entirely.
    Disabled,
}

/// The clustering step, behind a seam so tests can count invocations.
///
/// The production implementation is [`ShippedCluster`], which delegates to the
/// shipped `suggest_decomposition` with a trait subject context.
///
/// # Examples
///
/// ```
/// use brain_trait::policy::Cluster;
/// use whitaker_common::decomposition_advice::{
///     DecompositionError,
///     DecompositionSuggestion,
///     MethodProfile,
/// };
///
/// struct Failing;
///
/// impl Cluster for Failing {
///     fn cluster(
///         &mut self,
///         _subject: &str,
///         methods: &[MethodProfile],
///     ) -> Result<Vec<DecompositionSuggestion>, DecompositionError> {
///         Err(DecompositionError::MissingFeatureMetadata {
///             vector_count: methods.len(),
///         })
///     }
/// }
///
/// let mut cluster = Failing;
/// assert!(
///     cluster.cluster("Parser", &[]).is_err(),
///     "the failing clusterer reports an error"
/// );
/// ```
pub trait Cluster {
    /// Cluster `methods` of `subject` into decomposition suggestions.
    ///
    /// # Errors
    ///
    /// Returns [`DecompositionError`] when the analysis rejects its own input.
    fn cluster(
        &mut self,
        subject: &str,
        methods: &[MethodProfile],
    ) -> Result<Vec<DecompositionSuggestion>, DecompositionError>;
}

/// The production [`Cluster`]: the shipped decomposition analysis for traits.
#[derive(Clone, Copy, Debug, Default)]
pub struct ShippedCluster;

impl Cluster for ShippedCluster {
    /// Delegate clustering to the shipped decomposition analysis.
    fn cluster(
        &mut self,
        subject: &str,
        methods: &[MethodProfile],
    ) -> Result<Vec<DecompositionSuggestion>, DecompositionError> {
        let context = DecompositionContext::new(subject, SubjectKind::Trait);
        suggest_decomposition(&context, methods)
    }
}

/// Decide the advice for a reportable trait with `methods` profiles.
///
/// The cap is applied before any clustering: zero disables advice, and a count
/// above the cap omits it with a note naming both numbers. Only a count at or
/// below the cap clusters.
///
/// # Examples
///
/// ```
/// use brain_trait::policy::{Advice, Cluster, advice_for};
/// use whitaker_common::decomposition_advice::MethodProfileBuilder;
///
/// #[derive(Default)]
/// struct Counting(usize);
///
/// impl Cluster for Counting {
///     fn cluster(
///         &mut self,
///         _subject: &str,
///         _methods: &[whitaker_common::decomposition_advice::MethodProfile],
///     ) -> Result<
///         Vec<whitaker_common::decomposition_advice::DecompositionSuggestion>,
///         whitaker_common::decomposition_advice::DecompositionError,
///     > {
///         self.0 += 1;
///         Ok(Vec::new())
///     }
/// }
///
/// let mut cluster = Counting::default();
/// let methods = vec![MethodProfileBuilder::new("run").build()];
/// assert_eq!(
///     advice_for("Wide", &methods, 0, &mut cluster),
///     Advice::Disabled,
///     "a zero cap disables advice"
/// );
/// assert_eq!(cluster.0, 0, "a zero cap never clusters");
/// ```
#[must_use]
pub fn advice_for(
    subject: &str,
    methods: &[MethodProfile],
    cap: usize,
    cluster: &mut impl Cluster,
) -> Advice {
    if cap == 0 {
        return Advice::Disabled;
    }
    if methods.len() > cap {
        return Advice::OmittedTooManyMethods {
            methods: methods.len(),
            cap,
        };
    }
    match cluster.cluster(subject, methods) {
        Ok(suggestions) => Advice::Suggestions(suggestions),
        Err(error) => Advice::Unavailable(error),
    }
}

#[cfg(test)]
#[path = "tests/advice_notes.rs"]
mod notes_tests;
#[cfg(test)]
#[path = "tests/advice.rs"]
mod tests;
