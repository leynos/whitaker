//! The structured finding the driver renders.
//!
//! ADR 0015 language rule 1 keeps prose out of the policy: a finding carries
//! measured values and structured advice, and [`mod@crate::policy::render`]
//! turns that into text. Roadmap item 6.5.1 adds a location field here without
//! changing anything else.

use whitaker_common::brain_trait_metrics::{TraitMetrics, evaluation::BrainTraitDisposition};

use crate::policy::{Advice, Escalation, OrderKey};

/// One reportable trait, ready to render.
///
/// `H` is the driver's subject handle. The driver supplies its `HirId` and
/// identifier span; policy tests use a plain `u32`.
///
/// # Examples
///
/// ```
/// use brain_trait::policy::{Advice, BrainTraitFinding, FindingParts, OrderKey, SourcePosition};
/// use whitaker_common::brain_trait_metrics::{
///     TraitMetricsBuilder,
///     evaluation::BrainTraitDisposition,
/// };
///
/// let mut builder = TraitMetricsBuilder::new("Parser");
/// for index in 0..18 {
///     builder.add_required_method(format!("method_{index}"));
/// }
/// builder.add_default_method("parse_all", 40, false);
/// builder.add_associated_type("Output");
///
/// let finding = BrainTraitFinding::new(FindingParts {
///     handle: 0_u32,
///     order: OrderKey::new("demo::Parser", "Parser", SourcePosition::new(1, 12), 0),
///     metrics: builder.build(),
///     disposition: BrainTraitDisposition::Warn,
///     escalations: Vec::new(),
///     advice: Advice::Disabled,
/// });
///
/// assert_eq!(
///     finding.metrics.implementor_burden(),
///     18,
///     "the finding carries the measured implementor burden"
/// );
/// assert_eq!(
///     finding.disposition,
///     BrainTraitDisposition::Warn,
///     "the finding keeps the evaluator's disposition"
/// );
/// ```
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BrainTraitFinding<H> {
    /// The driver's handle for the trait.
    pub handle: H,
    /// The trait's position in the total order.
    pub order: OrderKey,
    /// The measured metrics.
    pub metrics: TraitMetrics,
    /// The disposition the shipped evaluator assigned.
    pub disposition: BrainTraitDisposition,
    /// The deny conditions that fired, in [escalation order](crate::policy::escalations).
    pub escalations: Vec<Escalation>,
    /// The decomposition advice, or why there is none.
    pub advice: Advice,
}

impl<H> BrainTraitFinding<H> {
    /// Build a finding from its parts.
    ///
    /// # Examples
    ///
    /// ```
    /// use brain_trait::policy::{Advice, BrainTraitFinding, FindingParts, OrderKey, SourcePosition};
    /// use whitaker_common::brain_trait_metrics::{
    ///     TraitMetricsBuilder,
    ///     evaluation::BrainTraitDisposition,
    /// };
    ///
    /// let finding = BrainTraitFinding::new(FindingParts {
    ///     handle: 1_u32,
    ///     order: OrderKey::new("demo::Empty", "Empty", SourcePosition::new(2, 5), 1),
    ///     metrics: TraitMetricsBuilder::new("Empty").build(),
    ///     disposition: BrainTraitDisposition::Pass,
    ///     escalations: Vec::new(),
    ///     advice: Advice::Disabled,
    /// });
    /// assert_eq!(
    ///     finding.order.subject_name, "Empty",
    ///     "the finding carries the subject name"
    /// );
    /// ```
    #[must_use]
    // Not `const`: destructuring `FindingParts` drops its `Vec` fields, which a
    // constant function cannot do (rustc `E0493`). Clippy does not suggest it
    // for this shape either, so no expectation is needed.
    pub fn new(parts: FindingParts<H>) -> Self {
        Self {
            handle: parts.handle,
            order: parts.order,
            metrics: parts.metrics,
            disposition: parts.disposition,
            escalations: parts.escalations,
            advice: parts.advice,
        }
    }
}

/// The values a [`BrainTraitFinding`] is assembled from.
///
/// They travel together through finalization and nothing else reads them
/// individually, so grouping them names the concept and keeps the
/// constructor within the argument limit.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FindingParts<H> {
    /// The driver's handle for the trait.
    pub handle: H,
    /// The trait's position in the total order.
    pub order: OrderKey,
    /// The measured metrics.
    pub metrics: TraitMetrics,
    /// The disposition the shipped evaluator assigned.
    pub disposition: BrainTraitDisposition,
    /// The deny conditions that fired.
    pub escalations: Vec<Escalation>,
    /// The decomposition advice, or why there is none.
    pub advice: Advice,
}
