//! Reportability and escalation for a measured trait.
//!
//! The shipped [`evaluate_brain_trait`] answers "pass, warn, or deny" for a
//! fully measured trait. The lint needs a slightly different question answered:
//! *should there be a finding at all?* Under the shipped conjunction, a trait
//! reports when the warn rule holds or when `methods >= methods_deny`. The
//! shipped evaluator's `Deny` disposition includes only the method-count
//! condition, and `Warn` needs both the method count and the default-method CC
//! sum, so the reportable set and the non-`Pass` set coincide. This wrapper
//! exists because the gate's soundness proof and the reportability tests need
//! one place that states the distinction explicitly, and because the port's
//! escalation note needs the deny condition. `evaluate_brain_trait` in the
//! published `whitaker-common` is unchanged.

use whitaker_common::brain_trait_metrics::{
    TraitMetrics,
    evaluation::{BrainTraitDisposition, BrainTraitThresholds, evaluate_brain_trait},
};

use crate::policy::BrainTraitSettings;

/// A deny condition that fired, with the configured value that made it fire.
///
/// # Examples
///
/// ```
/// use brain_trait::policy::Escalation;
///
/// let escalation = Escalation::Methods {
///     threshold: 30,
///     observed: 33,
/// };
/// assert!(
///     escalation.describe().contains("33 methods >= 30"),
///     "the note names the configured threshold"
/// );
/// ```
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Escalation {
    /// The trait's total method count reached the deny threshold.
    Methods {
        /// The configured `methods_deny`.
        threshold: usize,
        /// The measured total method count.
        observed: usize,
    },
}

impl Escalation {
    /// Render the escalation condition with its configured value.
    ///
    /// # Examples
    ///
    /// ```
    /// use brain_trait::policy::Escalation;
    ///
    /// assert_eq!(
    ///     Escalation::Methods {
    ///         threshold: 30,
    ///         observed: 30
    ///     }
    ///     .describe(),
    ///     "30 methods >= 30",
    ///     "the note names the observed count and the threshold",
    /// );
    /// ```
    #[must_use]
    pub fn describe(self) -> String {
        match self {
            Self::Methods {
                threshold,
                observed,
            } => format!("{observed} methods >= {threshold}"),
        }
    }
}

/// Decide whether a measured trait produces a finding, and with what disposition.
///
/// Returns `None` when the trait must not be reported. Otherwise returns the
/// disposition the shipped evaluator assigned, so a `Deny` finding keeps its
/// disposition as a value for roadmap item 6.5.1 to map onto SARIF `error`.
///
/// The trait lint has no independent complexity trigger: `default_cc_warn`
/// alone never reports, because the shipped warn rule is a conjunction and the
/// deny rule reads only the method count. The gate's skip condition depends on
/// that fact, and the Verus proof (`verus/brain_trait_gate/mod.rs`) states it.
///
/// # Examples
///
/// ```
/// use brain_trait::policy::{BrainTraitConfig, reportability};
/// use whitaker_common::brain_trait_metrics::TraitMetricsBuilder;
///
/// let settings = BrainTraitConfig::default().into_settings();
/// let mut builder = TraitMetricsBuilder::new("Narrow");
/// builder.add_default_method("heavy", 50, false);
///
/// assert!(
///     reportability(&builder.build(), &settings).is_none(),
///     "a single complex default cannot report without the method count",
/// );
/// ```
#[must_use]
pub const fn reportability(
    metrics: &TraitMetrics,
    settings: &BrainTraitSettings,
) -> Option<BrainTraitDisposition> {
    let thresholds = &settings.thresholds;
    let methods = metrics.required_method_count() + metrics.default_method_count();
    let warns = methods >= thresholds.methods_warn()
        && metrics.default_method_cc_sum() >= thresholds.default_cc_warn();
    let is_reportable = warns || methods >= thresholds.methods_deny();

    if !is_reportable {
        return None;
    }
    Some(evaluate_brain_trait(metrics, thresholds))
}

/// List exactly the deny conditions that fired, in a stable order.
///
/// The trait lint has one deny condition, so the list is empty or holds one
/// entry; the order is therefore already byte-stable for a given measurement.
///
/// # Examples
///
/// ```
/// use brain_trait::policy::{BrainTraitConfig, Escalation, escalations};
/// use whitaker_common::brain_trait_metrics::TraitMetricsBuilder;
///
/// let settings = BrainTraitConfig::default().into_settings();
/// let mut builder = TraitMetricsBuilder::new("Hub");
/// for index in 0..30 {
///     builder.add_required_method(format!("m{index}"));
/// }
///
/// let fired = escalations(&builder.build(), &settings.thresholds);
/// assert_eq!(
///     fired,
///     vec![Escalation::Methods {
///         threshold: 30,
///         observed: 30,
///     }],
///     "one method-count escalation fires at the boundary",
/// );
/// ```
#[must_use]
pub fn escalations(metrics: &TraitMetrics, thresholds: &BrainTraitThresholds) -> Vec<Escalation> {
    let methods = metrics.required_method_count() + metrics.default_method_count();
    let mut fired = Vec::new();

    if methods >= thresholds.methods_deny() {
        fired.push(Escalation::Methods {
            threshold: thresholds.methods_deny(),
            observed: methods,
        });
    }

    fired
}

#[cfg(test)]
#[path = "tests/report_escalation.rs"]
mod escalation_tests;
#[cfg(test)]
#[path = "tests/report.rs"]
mod tests;
