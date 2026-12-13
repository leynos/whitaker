//! Reportability and escalation for a measured subject.
//!
//! The shipped [`evaluate_brain_type`] answers "pass, warn, or deny" for a
//! fully measured type. The lint needs a slightly different question answered:
//! *should there be a finding at all?* Under Decision 3, low cohesion alone is
//! common in ordinary code — a handful of small, unrelated helpers on a data
//! type — so `LCOM4 >= lcom4_deny` escalates a subject that is already
//! reportable rather than creating one. `evaluate_brain_type` in the published
//! `whitaker-common` is unchanged; the distinction lives here.

use whitaker_common::brain_type_metrics::{
    TypeMetrics,
    evaluation::{BrainTypeDisposition, BrainTypeThresholds, evaluate_brain_type},
};

use crate::policy::BrainTypeSettings;

/// A deny condition that fired, with the configured value that made it fire.
///
/// # Examples
///
/// ```
/// use brain_type::policy::Escalation;
///
/// let escalation = Escalation::Wmc {
///     threshold: 100,
///     observed: 120,
/// };
/// assert!(
///     escalation.describe().contains("WMC >= 100"),
///     "the note names the configured threshold"
/// );
/// ```
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Escalation {
    /// WMC reached the deny threshold.
    Wmc {
        /// The configured `wmc_deny`.
        threshold: usize,
        /// The measured WMC.
        observed: usize,
    },
    /// The brain method count reached the deny threshold.
    BrainMethods {
        /// The configured `brain_method_deny_count`.
        threshold: usize,
        /// The measured brain method count.
        observed: usize,
    },
    /// LCOM4 reached the deny threshold.
    Lcom4 {
        /// The configured `lcom4_deny`.
        threshold: usize,
        /// The measured LCOM4.
        observed: usize,
    },
}

impl Escalation {
    /// Render the escalation condition with its configured value.
    ///
    /// # Examples
    ///
    /// ```
    /// use brain_type::policy::Escalation;
    ///
    /// assert_eq!(
    ///     Escalation::BrainMethods {
    ///         threshold: 2,
    ///         observed: 3
    ///     }
    ///     .describe(),
    ///     "3 brain methods >= 2",
    ///     "the note names the observed count and the threshold",
    /// );
    /// ```
    #[must_use]
    pub fn describe(self) -> String {
        match self {
            Self::Wmc {
                threshold,
                observed,
            } => format!("WMC >= {threshold} (measured {observed})"),
            Self::BrainMethods {
                threshold,
                observed,
            } => {
                format!("{observed} brain methods >= {threshold}")
            }
            Self::Lcom4 {
                threshold,
                observed,
            } => format!("LCOM4 >= {threshold} (measured {observed})"),
        }
    }
}

/// Decide whether a measured subject produces a finding, and with what disposition.
///
/// Returns `None` when the subject must not be reported. Otherwise returns the
/// disposition the shipped evaluator assigned, so a `Deny` finding keeps its
/// disposition as a value for roadmap item 6.5.1 to map onto SARIF `error`.
///
/// The rules under Decision 3 are: report when the warn rule holds, or when
/// `WMC >= wmc_deny`, or when `brain methods >= brain_method_deny_count`.
/// `LCOM4 >= lcom4_deny` alone never reports.
///
/// # Examples
///
/// ```
/// use brain_type::policy::{BrainTypeConfig, reportability};
/// use whitaker_common::brain_type_metrics::TypeMetricsBuilder;
///
/// let settings = BrainTypeConfig::default().into_settings();
/// let mut builder = TypeMetricsBuilder::new("Colour", 25, 80);
/// builder.add_method("red", 2, 1);
/// builder.add_method("green", 2, 1);
/// builder.set_lcom4(4);
/// builder.set_foreign_reach(0);
///
/// assert!(
///     reportability(&builder.build(), &settings).is_none(),
///     "low cohesion alone does not report a type",
/// );
/// ```
#[must_use]
pub const fn reportability(
    metrics: &TypeMetrics,
    settings: &BrainTypeSettings,
) -> Option<BrainTypeDisposition> {
    let thresholds = &settings.thresholds;

    // Reportability is computed from the Decision 3 conditions, not from the
    // disposition. `evaluate_brain_type` returns `Deny` when *any* deny
    // condition holds, and that includes `LCOM4 >= lcom4_deny` on its own —
    // which Decision 3 says escalates a reportable subject rather than
    // creating one. Deriving reportability from `disposition != Pass` would
    // therefore reintroduce exactly the behaviour the decision removed.
    let wmc = metrics.wmc();
    let brain_methods = metrics.brain_method_count();
    let warns = wmc >= thresholds.wmc_warn()
        && brain_methods >= 1
        && metrics.lcom4() >= thresholds.lcom4_warn();
    let is_reportable = warns
        || wmc >= thresholds.wmc_deny()
        || brain_methods >= thresholds.brain_method_deny_count();

    if !is_reportable {
        return None;
    }
    Some(evaluate_brain_type(metrics, thresholds))
}

/// List exactly the deny conditions that fired, in a stable order.
///
/// The order is WMC, then brain methods, then LCOM4, so the escalation note is
/// byte-stable for a given measurement.
///
/// # Examples
///
/// ```
/// use brain_type::policy::{BrainTypeConfig, Escalation, escalations};
/// use whitaker_common::brain_type_metrics::TypeMetricsBuilder;
///
/// let settings = BrainTypeConfig::default().into_settings();
/// let mut builder = TypeMetricsBuilder::new("Hub", 25, 80);
/// for _ in 0..12 {
///     builder.add_method("step", 9, 10);
/// }
/// builder.set_lcom4(1);
/// builder.set_foreign_reach(0);
///
/// let fired = escalations(&builder.build(), &settings.thresholds);
/// assert_eq!(fired.len(), 1, "only WMC reached its deny threshold");
/// assert!(
///     matches!(fired[0], Escalation::Wmc { .. }),
///     "the fired escalation is the WMC condition"
/// );
/// ```
#[must_use]
pub fn escalations(metrics: &TypeMetrics, thresholds: &BrainTypeThresholds) -> Vec<Escalation> {
    let mut fired = Vec::new();

    if metrics.wmc() >= thresholds.wmc_deny() {
        fired.push(Escalation::Wmc {
            threshold: thresholds.wmc_deny(),
            observed: metrics.wmc(),
        });
    }
    if metrics.brain_method_count() >= thresholds.brain_method_deny_count() {
        fired.push(Escalation::BrainMethods {
            threshold: thresholds.brain_method_deny_count(),
            observed: metrics.brain_method_count(),
        });
    }
    if metrics.lcom4() >= thresholds.lcom4_deny() {
        fired.push(Escalation::Lcom4 {
            threshold: thresholds.lcom4_deny(),
            observed: metrics.lcom4(),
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
