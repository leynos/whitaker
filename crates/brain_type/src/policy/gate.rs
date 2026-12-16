//! The phase-one gate.
//!
//! Phase one records only cheap scalars. Before phase two spends a body walk on
//! a subject, this predicate decides whether the subject is worth it. The gate
//! may exclude a subject only when no enabled rule could report it.
//!
//! The body mirrors the Verus specification `spec_admits` in
//! `verus/brain_type_gate/mod.rs`. The proof there establishes two properties:
//! soundness (an excluded subject is never reportable) and leastness (no sound
//! gate over phase-one scalars can exclude more). Leastness is the formal form
//! of ADR 0015's claim that no phase-one scalar bounds WMC: per-method
//! complexity is unbounded, so a subject with at least one method could always
//! turn out to be reportable.
//!
//! There is no `lcom4_deny` disjunct. Under Decision 3, low cohesion alone
//! never creates a finding, so a subject cannot become reportable merely by
//! having a large LCOM4.

use whitaker_common::brain_type_metrics::evaluation::BrainTypeThresholds;

/// The `Copy` projection of the deny thresholds the gate reads.
///
/// Keeping the gate's input narrow makes it obvious that no other setting can
/// change the gate's answer; a test constructs one directly without building
/// a full configuration.
///
/// # Examples
///
/// ```
/// use brain_type::policy::GateInputs;
///
/// let inputs = GateInputs {
///     wmc_deny: 100,
///     brain_method_deny_count: 2,
/// };
/// assert_eq!(
///     inputs.wmc_deny, 100,
///     "the gate input keeps the deny threshold"
/// );
/// ```
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct GateInputs {
    /// WMC at or above which the deny rule triggers.
    pub wmc_deny: usize,
    /// Brain method count at or above which the deny rule triggers.
    pub brain_method_deny_count: usize,
}

impl GateInputs {
    /// Project the gate inputs out of resolved thresholds.
    ///
    /// # Examples
    ///
    /// ```
    /// use brain_type::policy::{BrainTypeConfig, GateInputs};
    ///
    /// let settings = BrainTypeConfig::default().into_settings();
    /// assert_eq!(
    ///     GateInputs::from_thresholds(&settings.thresholds).wmc_deny,
    ///     100,
    ///     "the projection reads the deny threshold",
    /// );
    /// ```
    #[must_use]
    pub const fn from_thresholds(thresholds: &BrainTypeThresholds) -> Self {
        Self {
            wmc_deny: thresholds.wmc_deny(),
            brain_method_deny_count: thresholds.brain_method_deny_count(),
        }
    }
}

/// Decide whether phase two should capture a subject with `method_count` methods.
///
/// Returns `true` when the subject could be reportable. A subject with no
/// methods is excluded unless a deny threshold is zero, because every
/// reportability rule needs either a brain method (impossible with no methods)
/// or a deny threshold that a zero value already satisfies.
///
/// # Examples
///
/// ```
/// use brain_type::policy::{GateInputs, admits};
///
/// let defaults = GateInputs {
///     wmc_deny: 100,
///     brain_method_deny_count: 2,
/// };
/// assert!(
///     admits(defaults, 1),
///     "one method could carry unbounded complexity"
/// );
/// assert!(
///     !admits(defaults, 0),
///     "a method-less type cannot hold a brain method"
/// );
///
/// let zero_wmc = GateInputs {
///     wmc_deny: 0,
///     brain_method_deny_count: 2,
/// };
/// assert!(
///     admits(zero_wmc, 0),
///     "a zero deny threshold is satisfied by zero WMC"
/// );
/// ```
#[must_use]
pub const fn admits(inputs: GateInputs, method_count: usize) -> bool {
    method_count > 0 || inputs.wmc_deny == 0 || inputs.brain_method_deny_count == 0
}

#[cfg(test)]
#[path = "tests/gate.rs"]
mod tests;
