//! Phase-one collection and deterministic finalization.
//!
//! Phase one visits the crate's items and records, per trait subject, the
//! declaration handle and the cheap per-item scalars. Phase two happens in
//! [`SubjectAccumulator::finalize`]: subjects are taken in key order, the gate
//! is applied, and only admitted subjects are captured deeply.
//!
//! The accumulator is consumed by `finalize`, which is what makes "finalize
//! once" a compile-time property rather than a convention. The pass reaches it
//! through `std::mem::take` so the field can stay where it is.

use std::collections::BTreeMap;

use whitaker_common::brain_trait_metrics::evaluation::BrainTraitDisposition;

mod captured;

use captured::CapturedTrait;

use crate::policy::{
    BrainTraitFinding,
    BrainTraitSettings,
    Cluster,
    DeepCapture,
    FindingParts,
    GateInputs,
    OrderKey,
    PhaseOneItem,
    ShippedCluster,
    admits,
    advice_for,
    escalations,
    reportability,
};

/// One trait subject's phase-one record.
///
/// The declaration is optional because an item record may exist for a trait
/// whose declaration was dropped (for example a trait excluded by provenance);
/// a record with no declaration is dropped at finalization, because there is
/// nothing for a user to edit.
#[derive(Clone, Debug)]
pub struct SubjectRecord<H> {
    declaration: Option<(H, OrderKey)>,
    items: Vec<PhaseOneItem>,
}

impl<H> Default for SubjectRecord<H> {
    /// Create a record with no declaration and no items.
    fn default() -> Self {
        Self {
            declaration: None,
            items: Vec::new(),
        }
    }
}

impl<H> SubjectRecord<H> {
    /// Record the trait's declaration handle and order key.
    ///
    /// A later declaration for the same definition index replaces an earlier
    /// one. That cannot happen in valid HIR, but replacing keeps the record
    /// total rather than panicking on data-dependent input.
    pub fn declare(&mut self, handle: H, order: OrderKey) {
        self.declaration = Some((handle, order));
    }

    /// Record one direct item of the trait.
    pub fn add_item(&mut self, item: PhaseOneItem) { self.items.push(item); }

    /// Count the eligible methods: non-generated required and default methods.
    fn eligible_method_count(&self) -> usize {
        self.items
            .iter()
            .filter(|item| item.kind.is_method() && !item.is_generated)
            .count()
    }
}

/// An admitted trait: its order key, its items, and its declaration handle.
struct AdmittedSubject<H> {
    order: OrderKey,
    items: Vec<PhaseOneItem>,
    handle: H,
}

/// The ordered findings one finalization produced.
///
/// # Examples
///
/// ```
/// use brain_trait::policy::FinalizedFindings;
///
/// let findings: FinalizedFindings<u32> = FinalizedFindings::new(Vec::new());
/// assert!(
///     findings.findings().is_empty(),
///     "a new findings list must be empty"
/// );
/// ```
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FinalizedFindings<H> {
    findings: Vec<BrainTraitFinding<H>>,
}

impl<H> FinalizedFindings<H> {
    /// Wrap an already ordered finding list.
    #[must_use]
    pub const fn new(findings: Vec<BrainTraitFinding<H>>) -> Self { Self { findings } }

    /// Borrow the findings in emission order.
    #[must_use]
    pub fn findings(&self) -> &[BrainTraitFinding<H>] { &self.findings }

    /// Consume the wrapper and return the findings.
    #[must_use]
    pub fn into_findings(self) -> Vec<BrainTraitFinding<H>> { self.findings }
}

/// Phase-one state for one crate, keyed by the trait's local definition index.
///
/// `DefId` is not `Ord` on the pinned toolchain, so the map is keyed by the
/// local definition index (a `u32`) rather than by hashing.
///
/// # Examples
///
/// ```
/// use brain_trait::policy::SubjectAccumulator;
///
/// let accumulator: SubjectAccumulator<u32> = SubjectAccumulator::new();
/// assert!(
///     accumulator.is_empty(),
///     "a new accumulator must contain no subjects"
/// );
/// ```
#[derive(Clone, Debug)]
pub struct SubjectAccumulator<H> {
    records: BTreeMap<u32, SubjectRecord<H>>,
}

impl<H> Default for SubjectAccumulator<H> {
    /// Create an empty accumulator.
    fn default() -> Self { Self::new() }
}

impl<H> SubjectAccumulator<H> {
    /// Create an empty accumulator.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            records: BTreeMap::new(),
        }
    }

    /// Return `true` when no subject has been recorded.
    #[must_use]
    pub fn is_empty(&self) -> bool { self.records.is_empty() }

    /// Return the record for `def_index`, creating it if absent.
    pub fn record(&mut self, def_index: u32) -> &mut SubjectRecord<H> {
        self.records.entry(def_index).or_default()
    }

    /// Finalize every recorded subject in definition-path order.
    ///
    /// Consuming `self` is deliberate: it makes a second finalization a
    /// compile-time error rather than a runtime convention, which is the
    /// property VP-4 checks with a `compile_fail` doctest.
    ///
    /// Deciding what to capture is the core's job, not the adapter's: the gate
    /// runs here on the phase-one method count, and the port is called once per
    /// eligible method in definition-index order.
    ///
    /// # Examples
    ///
    /// ```
    /// use brain_trait::policy::{
    ///     BrainTraitConfig,
    ///     CapturedMethod,
    ///     DeepCapture,
    ///     OrderKey,
    ///     PhaseOneItem,
    ///     SourcePosition,
    ///     SubjectAccumulator,
    /// };
    /// use whitaker_common::{
    ///     brain_type_metrics::ForeignReferenceSet,
    ///     decomposition_advice::MethodProfileBuilder,
    /// };
    ///
    /// struct Bodyless;
    ///
    /// impl DeepCapture<u32> for Bodyless {
    ///     fn capture_method(
    ///         &mut self,
    ///         _subject: &u32,
    ///         item: &PhaseOneItem,
    ///         _foreign: &mut ForeignReferenceSet,
    ///     ) -> CapturedMethod {
    ///         CapturedMethod::new(0, MethodProfileBuilder::new(item.name.clone()).build())
    ///     }
    /// }
    ///
    /// let settings = BrainTraitConfig::default().into_settings();
    /// let mut accumulator = SubjectAccumulator::new();
    /// accumulator.record(0).declare(
    ///     7_u32,
    ///     OrderKey::new("demo::Plain", "Plain", SourcePosition::new(1, 1), 0),
    /// );
    ///
    /// let findings = accumulator.finalize(&settings, &mut Bodyless);
    /// assert!(
    ///     findings.findings().is_empty(),
    ///     "a method-less trait reports nothing"
    /// );
    /// ```
    ///
    /// A consumed accumulator cannot be finalized again:
    ///
    /// ```compile_fail
    /// use whitaker_common::brain_type_metrics::ForeignReferenceSet;
    /// use whitaker_common::decomposition_advice::MethodProfileBuilder;
    /// use brain_trait::policy::{
    ///     BrainTraitConfig, CapturedMethod, DeepCapture, PhaseOneItem, SubjectAccumulator,
    /// };
    ///
    /// struct Never;
    ///
    /// impl DeepCapture<u32> for Never {
    ///     fn capture_method(
    ///         &mut self,
    ///         _subject: &u32,
    ///         item: &PhaseOneItem,
    ///         _foreign: &mut ForeignReferenceSet,
    ///     ) -> CapturedMethod {
    ///         CapturedMethod::new(0, MethodProfileBuilder::new(item.name.clone()).build())
    ///     }
    /// }
    ///
    /// let settings = BrainTraitConfig::default().into_settings();
    /// let accumulator: SubjectAccumulator<u32> = SubjectAccumulator::new();
    /// let _ = accumulator.finalize(&settings, &mut Never);
    /// let _ = accumulator.finalize(&settings, &mut Never);
    /// ```
    #[must_use]
    pub fn finalize(
        self,
        settings: &BrainTraitSettings,
        deep: &mut impl DeepCapture<H>,
    ) -> FinalizedFindings<H> {
        self.finalize_with_cluster(settings, deep, &mut ShippedCluster)
    }

    /// Finalize with an injected clustering step.
    ///
    /// The driver uses the shipped clusterer through [`Self::finalize`]. Tests
    /// inject a counting cluster to prove that clustering never runs for a
    /// subject the gate excludes or the reportability rules do not report.
    #[must_use]
    pub fn finalize_with_cluster(
        self,
        settings: &BrainTraitSettings,
        deep: &mut impl DeepCapture<H>,
        cluster: &mut impl Cluster,
    ) -> FinalizedFindings<H> {
        let mut admitted = admitted_subjects(self.records, settings);
        admitted.sort_by(|left, right| left.order.cmp(&right.order));

        let mut findings = Vec::new();
        for subject in admitted {
            if let Some(finding) = finalize_subject(deep, cluster, settings, subject) {
                findings.push(finding);
            }
        }

        FinalizedFindings::new(findings)
    }
}

/// Apply the gate and the declaration filter, keeping only admitted subjects.
fn admitted_subjects<H>(
    records: BTreeMap<u32, SubjectRecord<H>>,
    settings: &BrainTraitSettings,
) -> Vec<AdmittedSubject<H>> {
    let gate = GateInputs::from_thresholds(&settings.thresholds);
    records
        .into_values()
        .filter_map(|record| {
            let eligible = record.eligible_method_count();
            let (handle, order) = record.declaration?;
            admits(gate, eligible).then_some(AdmittedSubject {
                order,
                items: record.items,
                handle,
            })
        })
        .collect()
}

/// Capture, measure, decide and advise one admitted subject.
///
/// Returning `None` drops the subject's deep data immediately, so a large crate
/// holds at most one subject's captures at a time.
fn finalize_subject<H>(
    deep: &mut impl DeepCapture<H>,
    cluster: &mut impl Cluster,
    settings: &BrainTraitSettings,
    subject: AdmittedSubject<H>,
) -> Option<BrainTraitFinding<H>> {
    let AdmittedSubject {
        order,
        mut items,
        handle,
    } = subject;
    items.sort_by_key(|item| item.def_index);

    let mut captured = CapturedTrait::new(&order.subject_name);
    captured.capture(deep, &handle, &items);
    let metrics = captured.metrics();
    let disposition = reportability(&metrics, settings)?;
    let advice = advice_for(
        &order.subject_name,
        &captured.profiles,
        settings.max_methods_for_advice,
        cluster,
    );
    let finding = BrainTraitFinding::new(FindingParts {
        handle,
        order,
        metrics,
        disposition,
        escalations: Vec::new(),
        advice,
    });
    Some(with_escalations(finding, settings))
}

/// Attach the deny conditions that fired.
fn with_escalations<H>(
    finding: BrainTraitFinding<H>,
    settings: &BrainTraitSettings,
) -> BrainTraitFinding<H> {
    let fired = if finding.disposition == BrainTraitDisposition::Deny {
        escalations(&finding.metrics, &settings.thresholds)
    } else {
        Vec::new()
    };
    BrainTraitFinding {
        escalations: fired,
        ..finding
    }
}

/// Build the metrics and profiles from one subject's items.
///
/// The implementation lives in the private `captured` sibling module.
#[cfg(test)]
#[path = "../tests/accumulator.rs"]
mod tests;
