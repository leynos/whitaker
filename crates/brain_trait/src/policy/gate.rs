//! The phase-one gate.
//!
//! Phase one records only cheap scalars, including the trait's method count.
//! Before phase two spends a signature enumeration and body walk on a subject,
//! this predicate decides whether the subject is worth it. The gate may
//! exclude a subject only when no enabled rule could report it.
//!
//! The body mirrors the Verus specification `spec_admits` in
//! `verus/brain_trait_gate/mod.rs`. The proof there establishes soundness (a
//! skipped subject evaluates to `Pass` for every possible default-method
//! complexity sum) and that gated evaluation equals unconditional evaluation.
//! There is no claim of optimal filtering: the gate admits a subject only when
//! its method count already reaches `methods_warn` or `methods_deny`, and
//! admission can still yield `Pass` when the warn rule's complexity condition
//! does not hold.

use whitaker_common::brain_trait_metrics::evaluation::BrainTraitThresholds;

/// The `Copy` projection of the thresholds the gate reads.
///
/// Keeping the gate's input narrow makes it obvious that no other setting can
/// change the gate's answer; a test constructs one directly without building
/// a full configuration.
///
/// # Examples
///
/// ```
/// use brain_trait::policy::GateInputs;
///
/// let inputs = GateInputs {
///     methods_warn: 20,
///     methods_deny: 30,
/// };
/// assert_eq!(
///     inputs.methods_deny, 30,
///     "the gate input keeps the deny threshold"
/// );
/// ```
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct GateInputs {
    /// Total method count at or above which the warn rule's method condition
    /// is met.
    pub methods_warn: usize,
    /// Total method count at or above which the deny rule triggers.
    pub methods_deny: usize,
}

impl GateInputs {
    /// Project the gate inputs out of resolved thresholds.
    ///
    /// # Examples
    ///
    /// ```
    /// use brain_trait::policy::{BrainTraitConfig, GateInputs};
    ///
    /// let settings = BrainTraitConfig::default().into_settings();
    /// assert_eq!(
    ///     GateInputs::from_thresholds(&settings.thresholds).methods_deny,
    ///     30,
    ///     "the projection reads the deny threshold",
    /// );
    /// ```
    #[must_use]
    pub const fn from_thresholds(thresholds: &BrainTraitThresholds) -> Self {
        Self {
            methods_warn: thresholds.methods_warn(),
            methods_deny: thresholds.methods_deny(),
        }
    }
}

/// Decide whether phase two should capture a trait with `method_count` methods.
///
/// Returns `true` when either count threshold is reached, so the deny rule can
/// fire or the warn rule's count condition can be met. A subject is skipped
/// only when both thresholds exceed the count; then neither the warn rule nor
/// the deny rule can hold for any complexity sum.
///
/// # Examples
///
/// ```
/// use brain_trait::policy::{GateInputs, admits};
///
/// let defaults = GateInputs {
///     methods_warn: 20,
///     methods_deny: 30,
/// };
/// assert!(admits(defaults, 20), "the warn method boundary admits");
/// assert!(
///     !admits(defaults, 19),
///     "one below every count threshold is skipped"
/// );
///
/// let zero_warn = GateInputs {
///     methods_warn: 0,
///     methods_deny: 30,
/// };
/// assert!(
///     admits(zero_warn, 0),
///     "a zero warn threshold admits even a method-less subject"
/// );
/// ```
#[must_use]
pub const fn admits(inputs: GateInputs, method_count: usize) -> bool {
    method_count >= inputs.methods_warn || method_count >= inputs.methods_deny
}

#[cfg(test)]
#[path = "tests/gate.rs"]
mod tests;
