//! Lifecycle, gate-application and escalation tests for the accumulator.

use pretty_assertions::assert_eq;
use whitaker_common::decomposition_advice::{
    DecompositionError,
    DecompositionSuggestion,
    MethodProfile,
};

use super::{Recording, SubjectAccumulator, declare, low_settings};
use crate::policy::{Advice, BrainTraitConfig, BrainTraitSettings, Cluster, PhaseOneItem};

/// A clusterer that counts its calls and recommends nothing.
#[derive(Default)]
struct CountingCluster {
    /// Number of `cluster` calls observed.
    calls: usize,
}

impl Cluster for CountingCluster {
    /// Count the call and return no suggestions.
    fn cluster(
        &mut self,
        _subject: &str,
        _methods: &[MethodProfile],
    ) -> Result<Vec<DecompositionSuggestion>, DecompositionError> {
        self.calls += 1;
        Ok(Vec::new())
    }
}

/// Return the shipped default settings.
fn settings() -> BrainTraitSettings { BrainTraitConfig::default().into_settings() }

/// Check the gate excludes a trait below both count thresholds before capture.
#[test]
fn a_trait_below_both_count_thresholds_is_never_captured() {
    let mut accumulator = SubjectAccumulator::new();
    declare(&mut accumulator, 0, "Narrow");
    let record = accumulator.record(0);
    record.add_item(PhaseOneItem::required_method(1, "a"));
    record.add_item(PhaseOneItem::default_method(2, "heavy", 10));

    let mut capture = Recording::new(|_| 30);
    let findings = accumulator.finalize(&settings(), &mut capture);
    assert!(findings.findings().is_empty(), "Narrow reports nothing");
    assert_eq!(capture.call_count, 0, "the gate excluded it before capture");
}

/// Check a zero deny threshold admits a method-less trait.
#[test]
fn zero_deny_threshold_admits_a_method_less_trait() {
    let mut accumulator = SubjectAccumulator::new();
    declare(&mut accumulator, 0, "Empty");
    let settings = BrainTraitConfig {
        methods_deny: 0,
        ..BrainTraitConfig::default()
    }
    .into_settings();
    let mut capture = Recording::new(|_| 0);
    let findings = accumulator.finalize(&settings, &mut capture);
    let finding = findings.findings().first().expect("Empty denies");
    assert_eq!(
        finding.metrics.required_method_count() + finding.metrics.default_method_count(),
        0,
        "the trait has no methods"
    );
}

/// Check clustering never runs for an unreportable trait.
#[test]
fn an_unreportable_trait_is_never_clustered() {
    let mut accumulator = SubjectAccumulator::new();
    declare(&mut accumulator, 0, "Engine");
    {
        let record = accumulator.record(0);
        record.add_item(PhaseOneItem::default_method(1, "a", 1));
        record.add_item(PhaseOneItem::default_method(2, "b", 1));
        record.add_item(PhaseOneItem::default_method(3, "c", 1));
    }

    let mut capture = Recording::new(|_| 1);
    let mut cluster = CountingCluster::default();
    let findings = accumulator.finalize_with_cluster(&low_settings(), &mut capture, &mut cluster);
    assert!(findings.findings().is_empty(), "Engine passes");
    assert_eq!(
        capture.call_count, 3,
        "the gate admitted and captured all three methods"
    );
    assert_eq!(
        cluster.calls, 0,
        "clustering never runs for a trait that is not reportable"
    );
}

/// Check a record with no declaration produces no finding.
#[test]
fn a_record_without_a_declaration_is_dropped() {
    let mut accumulator = SubjectAccumulator::new();
    accumulator
        .record(9)
        .add_item(PhaseOneItem::required_method(1, "run"));
    let mut capture = Recording::new(|_| 30);
    let findings = accumulator.finalize(&low_settings(), &mut capture);
    assert!(
        findings.findings().is_empty(),
        "a record without a declaration has nothing to report"
    );
}

/// Check a fresh accumulator has no state, matching a per-crate reset.
#[test]
fn a_fresh_accumulator_has_no_records() {
    let mut first = SubjectAccumulator::new();
    declare(&mut first, 0, "First");
    first
        .record(0)
        .add_item(PhaseOneItem::required_method(1, "run"));
    let second: SubjectAccumulator<u32> = SubjectAccumulator::new();
    assert!(
        second.is_empty(),
        "a new accumulator starts clean for the next crate"
    );
}

/// Check a finalized accumulator leaves no state for the next crate.
///
/// The adapter replaces the accumulator in `check_crate` before any item is
/// visited, so a trait from a previous crate can never leak into the next
/// crate's findings even when both define a subject with the same name.
#[test]
fn a_finalized_accumulator_leaves_nothing_for_the_next_crate() {
    let mut capture = Recording::new(|_| 30);
    let mut previous = SubjectAccumulator::new();
    declare(&mut previous, 0, "Shared");
    for index in 0..6 {
        previous
            .record(0)
            .add_item(PhaseOneItem::required_method(index, format!("m{index}")));
    }
    let previous_findings = previous.finalize(&low_settings(), &mut capture);
    assert_eq!(
        previous_findings.findings().len(),
        1,
        "the previous crate produced its finding"
    );

    let next: SubjectAccumulator<u32> = SubjectAccumulator::new();
    let next_findings = next.finalize(&low_settings(), &mut capture);
    assert!(
        next_findings.findings().is_empty(),
        "the next crate starts from an empty accumulator"
    );
}

/// Check a denied finding carries its escalation list.
#[test]
fn a_denied_finding_carries_its_escalations() {
    let mut accumulator = SubjectAccumulator::new();
    declare(&mut accumulator, 0, "Hub");
    for index in 0..6 {
        accumulator
            .record(0)
            .add_item(PhaseOneItem::required_method(index, format!("m{index}")));
    }

    let mut capture = Recording::new(|_| 30);
    let findings = accumulator.finalize(&low_settings(), &mut capture);
    let finding = findings.findings().first().expect("Hub denies");
    assert!(
        !finding.escalations.is_empty(),
        "a denied finding names the conditions that fired"
    );
}

/// Check a warned finding carries no escalations and may carry advice.
#[test]
fn a_warned_finding_carries_no_escalations() {
    let mut accumulator = SubjectAccumulator::new();
    declare(&mut accumulator, 0, "Parser");
    let record = accumulator.record(0);
    record.add_item(PhaseOneItem::required_method(1, "a"));
    record.add_item(PhaseOneItem::required_method(2, "b"));
    record.add_item(PhaseOneItem::default_method(3, "heavy", 5));

    let mut capture = Recording::new(|name| if name == "heavy" { 20 } else { 0 });
    let findings = accumulator.finalize(&low_settings(), &mut capture);
    let finding = findings.findings().first().expect("Parser warns");
    assert!(
        finding.escalations.is_empty(),
        "a warned trait escalates nothing"
    );
    assert!(
        matches!(finding.advice, Advice::Suggestions(_) | Advice::Disabled),
        "a warned trait carries suggestions or no advice"
    );
}
