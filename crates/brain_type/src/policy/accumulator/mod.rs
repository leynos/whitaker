//! Phase-one collection and deterministic finalization.
//!
//! Phase one visits the crate's items and records, per subject, the declaration
//! handle and the cheap per-method scalars. Phase two happens in
//! [`SubjectAccumulator::finalize`]: subjects are taken in key order, the gate is
//! applied, and only admitted subjects are captured deeply.
//!
//! The accumulator is consumed by `finalize`, which is what makes "finalize
//! once" a compile-time property rather than a convention. The pass reaches it
//! through `std::mem::take` so the field can stay where it is.

use std::collections::BTreeMap;

use whitaker_common::brain_type_metrics::evaluation::BrainTypeDisposition;

mod captured;

use captured::CapturedSubject;

use crate::policy::{
    BrainTypeFinding,
    BrainTypeSettings,
    Cluster,
    DeepCapture,
    FindingParts,
    GateInputs,
    OrderKey,
    PhaseOneMethod,
    ShippedCluster,
    admits,
    advice_for,
    escalations,
    reportability,
};

/// One subject's phase-one record.
///
/// The declaration is optional because an `impl` block may be visited before
/// the type it implements is declared. A record with no declaration is dropped
/// at finalization: the type is not in this crate's source, so there is nothing
/// for a user to edit.
#[derive(Clone, Debug)]
pub struct SubjectRecord<H> {
    declaration: Option<(H, OrderKey)>,
    methods: Vec<PhaseOneMethod>,
}

impl<H> Default for SubjectRecord<H> {
    /// Create a record with no declaration and no methods.
    fn default() -> Self {
        Self {
            declaration: None,
            methods: Vec::new(),
        }
    }
}

impl<H> SubjectRecord<H> {
    /// Record the subject's declaration handle and order key.
    ///
    /// A later declaration for the same definition index replaces an earlier
    /// one. That cannot happen in valid HIR, but replacing keeps the record
    /// total rather than panicking on data-dependent input.
    pub fn declare(&mut self, handle: H, order: OrderKey) {
        self.declaration = Some((handle, order));
    }

    /// Record one authored method of the subject.
    pub fn add_method(&mut self, method: PhaseOneMethod) { self.methods.push(method); }
}

/// An admitted subject: its order key, its methods, and its declaration handle.
struct AdmittedSubject<H> {
    order: OrderKey,
    methods: Vec<PhaseOneMethod>,
    handle: H,
}

/// The ordered findings one finalization produced.
///
/// # Examples
///
/// ```
/// use brain_type::policy::FinalizedFindings;
///
/// let findings: FinalizedFindings<u32> = FinalizedFindings::new(Vec::new());
/// assert!(
///     findings.findings().is_empty(),
///     "a new findings list must be empty"
/// );
/// ```
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FinalizedFindings<H> {
    findings: Vec<BrainTypeFinding<H>>,
}

impl<H> FinalizedFindings<H> {
    /// Wrap an already ordered finding list.
    #[must_use]
    pub const fn new(findings: Vec<BrainTypeFinding<H>>) -> Self { Self { findings } }

    /// Borrow the findings in emission order.
    #[must_use]
    pub fn findings(&self) -> &[BrainTypeFinding<H>] { &self.findings }

    /// Consume the wrapper and return the findings.
    #[must_use]
    pub fn into_findings(self) -> Vec<BrainTypeFinding<H>> { self.findings }
}

/// Phase-one state for one crate, keyed by the subject's local definition index.
///
/// `DefId` is not `Ord` on the pinned toolchain, so the map is keyed by the
/// local definition index (a `u32`) rather than by hashing.
///
/// # Examples
///
/// ```
/// use brain_type::policy::SubjectAccumulator;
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
    /// runs here on phase-one scalars, and the port is called once per admitted
    /// method in definition-index order.
    ///
    /// # Examples
    ///
    /// ```
    /// use brain_type::policy::{
    ///     BrainTypeConfig,
    ///     CapturedMethod,
    ///     DeepCapture,
    ///     OrderKey,
    ///     PhaseOneMethod,
    ///     SourcePosition,
    ///     SubjectAccumulator,
    /// };
    /// use whitaker_common::{
    ///     brain_type_metrics::ForeignReferenceSet,
    ///     decomposition_advice::MethodProfileBuilder,
    ///     lcom4::MethodInfo,
    /// };
    ///
    /// struct Bodyless;
    ///
    /// impl DeepCapture<u32> for Bodyless {
    ///     fn capture_method(
    ///         &mut self,
    ///         _subject: &u32,
    ///         method: &PhaseOneMethod,
    ///         _foreign: &mut ForeignReferenceSet,
    ///     ) -> CapturedMethod {
    ///         CapturedMethod::new(
    ///             0,
    ///             MethodInfo::new(
    ///                 method.name.clone(),
    ///                 std::collections::BTreeSet::new(),
    ///                 std::collections::BTreeSet::new(),
    ///             ),
    ///             MethodProfileBuilder::new(method.name.clone()).build(),
    ///         )
    ///     }
    /// }
    ///
    /// let settings = BrainTypeConfig::default().into_settings();
    /// let mut accumulator = SubjectAccumulator::new();
    /// accumulator.record(0).declare(
    ///     7_u32,
    ///     OrderKey::new("demo::Plain", "Plain", SourcePosition::new(1, 1), 0),
    /// );
    ///
    /// let findings = accumulator.finalize(&settings, &mut Bodyless);
    /// assert!(
    ///     findings.findings().is_empty(),
    ///     "a method-less type reports nothing"
    /// );
    /// ```
    ///
    /// A consumed accumulator cannot be finalized again:
    ///
    /// ```compile_fail
    /// use whitaker_common::brain_type_metrics::ForeignReferenceSet;
    /// use whitaker_common::{decomposition_advice::MethodProfileBuilder, lcom4::MethodInfo};
    /// use brain_type::policy::{
    ///     BrainTypeConfig, CapturedMethod, DeepCapture, PhaseOneMethod, SubjectAccumulator,
    /// };
    ///
    /// struct Never;
    ///
    /// impl DeepCapture<u32> for Never {
    ///     fn capture_method(
    ///         &mut self,
    ///         _subject: &u32,
    ///         method: &PhaseOneMethod,
    ///         _foreign: &mut ForeignReferenceSet,
    ///     ) -> CapturedMethod {
    ///         CapturedMethod::new(
    ///             0,
    ///             MethodInfo::new(
    ///                 method.name.clone(),
    ///                 std::collections::BTreeSet::new(),
    ///                 std::collections::BTreeSet::new(),
    ///             ),
    ///             MethodProfileBuilder::new(method.name.clone()).build(),
    ///         )
    ///     }
    /// }
    ///
    /// let settings = BrainTypeConfig::default().into_settings();
    /// let accumulator: SubjectAccumulator<u32> = SubjectAccumulator::new();
    /// let _ = accumulator.finalize(&settings, &mut Never);
    /// let _ = accumulator.finalize(&settings, &mut Never);
    /// ```
    #[must_use]
    pub fn finalize(
        self,
        settings: &BrainTypeSettings,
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
        settings: &BrainTypeSettings,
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
    settings: &BrainTypeSettings,
) -> Vec<AdmittedSubject<H>> {
    let gate = GateInputs::from_thresholds(&settings.thresholds);
    records
        .into_values()
        .filter_map(|record| {
            let (handle, order) = record.declaration?;
            admits(gate, record.methods.len()).then_some(AdmittedSubject {
                order,
                methods: record.methods,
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
    settings: &BrainTypeSettings,
    subject: AdmittedSubject<H>,
) -> Option<BrainTypeFinding<H>> {
    let AdmittedSubject {
        order,
        mut methods,
        handle,
    } = subject;
    methods.sort_by_key(|method| method.def_index);

    let mut captured = CapturedSubject::new(&order.subject_name, settings);
    captured.capture(deep, &handle, &methods);
    let metrics = captured.metrics();
    let disposition = reportability(&metrics, settings)?;
    let advice = advice_for(
        &order.subject_name,
        &captured.profiles,
        settings.max_methods_for_advice,
        cluster,
    );
    let finding = BrainTypeFinding::new(FindingParts {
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
    finding: BrainTypeFinding<H>,
    settings: &BrainTypeSettings,
) -> BrainTypeFinding<H> {
    let fired = if finding.disposition == BrainTypeDisposition::Deny {
        escalations(&finding.metrics, &settings.thresholds)
    } else {
        Vec::new()
    };
    BrainTypeFinding {
        escalations: fired,
        ..finding
    }
}

#[cfg(test)]
#[path = "../tests/accumulator.rs"]
mod tests;
#[cfg(test)]
#[path = "../tests/accumulator_foreign.rs"]
mod tests_foreign;
