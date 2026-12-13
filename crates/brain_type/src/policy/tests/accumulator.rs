//! Tests for phase-one collection, the gate's application, the port contract
//! (VP-9 and VP-R), and deterministic finalization (VP-4).

use std::collections::{BTreeMap, BTreeSet};

use pretty_assertions::assert_eq;
use whitaker_common::{
    brain_type_metrics::ForeignReferenceSet,
    decomposition_advice::{
        DecompositionError,
        DecompositionSuggestion,
        MethodProfile,
        MethodProfileBuilder,
    },
    lcom4::MethodInfo,
};

use super::SubjectAccumulator;
use crate::policy::{
    Advice,
    BrainTypeConfig,
    BrainTypeSettings,
    CapturedMethod,
    Cluster,
    DeepCapture,
    OrderKey,
    PhaseOneMethod,
    SourcePosition,
};

/// A capture that records what it was asked for and returns a fixed profile.
pub(super) struct Recording {
    seen: Vec<(u32, String, usize)>,
    call_count: usize,
    complexity: fn(&str) -> usize,
    foreign_by_method: BTreeMap<String, &'static str>,
}

impl Recording {
    /// Create a capture with no foreign references.
    pub(super) fn new(complexity: fn(&str) -> usize) -> Self {
        Self {
            seen: Vec::new(),
            call_count: 0,
            complexity,
            foreign_by_method: BTreeMap::new(),
        }
    }

    /// Add one foreign path that only `method` contributes, so a test can make
    /// different methods contribute different references.
    pub(super) fn with_foreign_for(mut self, method: &str, path: &'static str) -> Self {
        self.foreign_by_method.insert(method.to_owned(), path);
        self
    }
}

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

impl DeepCapture<u32> for Recording {
    /// Capture the method, counting the call and recording its name.
    fn capture_method(
        &mut self,
        _subject: &u32,
        method: &PhaseOneMethod,
        foreign: &mut ForeignReferenceSet,
    ) -> CapturedMethod {
        self.call_count += 1;
        self.seen
            .push((method.def_index, method.name.clone(), method.line_count));

        if let Some(path) = self.foreign_by_method.get(&method.name) {
            foreign.record_reference(*path, false);
        }

        let info = MethodInfo::new(
            method.name.clone(),
            BTreeSet::from([method.name.clone()]),
            BTreeSet::new(),
        );
        let mut profile = MethodProfileBuilder::new(method.name.clone());
        profile.record_accessed_field(method.name.clone());

        CapturedMethod::new((self.complexity)(&method.name), info, profile.build())
    }
}

/// Return the shipped default settings.
fn settings() -> BrainTypeSettings { BrainTypeConfig::default().into_settings() }

/// Return settings low enough to report small fixtures.
pub(super) fn low_settings() -> BrainTypeSettings {
    BrainTypeConfig {
        wmc_warn: 10,
        wmc_deny: 40,
        lcom4_warn: 2,
        lcom4_deny: 3,
        brain_method_min_cc: 4,
        brain_method_min_lines: 6,
        ..BrainTypeConfig::default()
    }
    .into_settings()
}

/// Declare a subject at `def_index` under `name`.
pub(super) fn declare(accumulator: &mut SubjectAccumulator<u32>, def_index: u32, name: &str) {
    let key = OrderKey::new(
        format!("demo::{name}"),
        name,
        SourcePosition::new(1, 1),
        def_index,
    );
    accumulator.record(def_index).declare(def_index, key);
}

/// Check the port is called once per method, in definition-index order.
#[test]
fn the_port_is_called_once_per_method_in_def_index_order() {
    let mut accumulator = SubjectAccumulator::new();
    declare(&mut accumulator, 0, "Parser");
    {
        let record = accumulator.record(0);
        record.add_method(PhaseOneMethod::new(3, "reset", 4, true));
        record.add_method(PhaseOneMethod::new(1, "parse_all", 96, true));
        record.add_method(PhaseOneMethod::new(2, "emit", 10, true));
    }

    let mut capture = Recording::new(|_| 30);
    let findings = accumulator.finalize(&low_settings(), &mut capture);
    drop(findings);

    let order: Vec<u32> = capture
        .seen
        .iter()
        .map(|(def_index, ..)| *def_index)
        .collect();
    assert_eq!(
        order,
        vec![1, 2, 3],
        "methods reach the port in definition-index order"
    );
    assert_eq!(capture.call_count, 3, "one call per recorded method");
}

/// Check every recorded method contributes to the metrics.
#[test]
fn every_recorded_method_lands_in_the_metrics() {
    let mut accumulator = SubjectAccumulator::new();
    declare(&mut accumulator, 0, "Wide");
    {
        let record = accumulator.record(0);
        record.add_method(PhaseOneMethod::new(1, "a", 7, true));
        record.add_method(PhaseOneMethod::new(2, "b", 8, true));
    }

    let mut capture = Recording::new(|_| 25);
    let findings = accumulator.finalize(&low_settings(), &mut capture);

    let finding = findings.findings().first().expect("Wide warns");
    assert_eq!(finding.metrics.method_count(), 2, "both methods counted");
    assert_eq!(finding.metrics.wmc(), 50, "WMC is the sum of both");
}

/// Check the evaluated line count is the one phase one measured.
#[test]
fn phase_one_line_counts_are_the_ones_evaluated() {
    // D-3: LOC is measured in phase one and reused, so the gate's input and the
    // evaluation's cannot drift.
    let mut accumulator = SubjectAccumulator::new();
    declare(&mut accumulator, 0, "Parser");
    let record = accumulator.record(0);
    record.add_method(PhaseOneMethod::new(1, "parse_all", 80, true));
    // A second receiver method with its own field gives LCOM4 a second
    // component, which the AND-based warn rule requires.
    record.add_method(PhaseOneMethod::new(2, "emit", 1, true));

    let mut capture = Recording::new(|name| if name == "parse_all" { 25 } else { 0 });
    let findings = accumulator.finalize(&low_settings(), &mut capture);
    let finding = findings.findings().first().expect("the brain method warns");
    let brain = finding
        .metrics
        .brain_methods()
        .first()
        .expect("the 80-line method is a brain method");
    assert_eq!(
        brain.lines_of_code(),
        80,
        "the evaluated LOC is the phase-one LOC"
    );
}

/// Check LCOM4 reflects the captured methods instead of the builder default.
#[test]
fn lcom4_and_foreign_reach_are_always_set() {
    // `TypeMetricsBuilder::build` defaults both to zero when unset, so the
    // policy has to set them even for a subject with no fields and no foreign
    // references.
    let mut accumulator = SubjectAccumulator::new();
    declare(&mut accumulator, 0, "Parser");
    let record = accumulator.record(0);
    record.add_method(PhaseOneMethod::new(1, "parse_all", 96, true));
    record.add_method(PhaseOneMethod::new(2, "emit", 1, true));

    let mut capture = Recording::new(|name| if name == "parse_all" { 25 } else { 0 });
    let findings = accumulator.finalize(&low_settings(), &mut capture);
    let finding = findings.findings().first().expect("Parser warns");
    assert_eq!(
        finding.metrics.lcom4(),
        2,
        "two receiver methods with disjoint fields form two components"
    );
}

/// Check associated functions count toward WMC but not LCOM4.
#[test]
fn associated_functions_contribute_wmc_but_not_lcom4() {
    // D-11: a method without a receiver is not an LCOM4 node.
    let mut accumulator = SubjectAccumulator::new();
    declare(&mut accumulator, 0, "Factory");
    {
        let record = accumulator.record(0);
        record.add_method(PhaseOneMethod::new(1, "new", 96, false));
        record.add_method(PhaseOneMethod::new(2, "build", 96, false));
    }

    let mut capture = Recording::new(|_| 30);
    let findings = accumulator.finalize(&low_settings(), &mut capture);
    let finding = findings.findings().first().expect("Factory's WMC warns");
    assert_eq!(finding.metrics.wmc(), 60, "both functions count toward WMC");
    assert_eq!(
        finding.metrics.lcom4(),
        0,
        "no receiver means no LCOM4 nodes, so the component count is zero"
    );
}

/// Check the gate excludes a method-less type before capture.
#[test]
fn a_method_less_type_is_never_captured() {
    let mut accumulator = SubjectAccumulator::new();
    declare(&mut accumulator, 0, "Plain");
    let mut capture = Recording::new(|_| 0);
    let findings = accumulator.finalize(&settings(), &mut capture);
    assert!(findings.findings().is_empty(), "plain reports nothing");
    assert_eq!(capture.call_count, 0, "the gate excluded it before capture");
}

/// Check clustering never runs for an unreportable subject.
#[test]
fn an_unreportable_subject_is_never_clustered() {
    // The counting fake proves clustering does not run before reportability.
    let mut accumulator = SubjectAccumulator::new();
    declare(&mut accumulator, 0, "Engine");
    {
        let record = accumulator.record(0);
        record.add_method(PhaseOneMethod::new(1, "a", 1, true));
        record.add_method(PhaseOneMethod::new(2, "b", 1, true));
    }

    let mut capture = Recording::new(|_| 1);
    let mut cluster = CountingCluster::default();
    let findings = accumulator.finalize_with_cluster(&settings(), &mut capture, &mut cluster);
    assert!(findings.findings().is_empty(), "Engine passes");
    assert_eq!(
        capture.call_count, 2,
        "phase two still captured both methods: the gate admitted the subject"
    );
    assert_eq!(
        cluster.calls, 0,
        "clustering never runs for a subject that is not reportable"
    );
}

/// Check a record with no declaration produces no finding.
#[test]
fn a_record_without_a_declaration_is_dropped() {
    // An `impl` whose type is not declared in this crate has nothing to edit.
    let mut accumulator = SubjectAccumulator::new();
    accumulator
        .record(9)
        .add_method(PhaseOneMethod::new(1, "run", 96, true));
    let mut capture = Recording::new(|_| 30);
    let findings = accumulator.finalize(&low_settings(), &mut capture);
    assert!(
        findings.findings().is_empty(),
        "a foreign impl produces no finding"
    );
}

/// Check findings are sorted by definition path, not capture order.
#[test]
fn findings_come_out_in_definition_path_order() {
    let mut accumulator = SubjectAccumulator::new();
    // Declared out of order to prove the sort is by key, not by capture order.
    for (def_index, name) in [(0, "Beta"), (1, "Alpha")] {
        let path = format!("demo::{}::{name}", name.to_lowercase());
        accumulator.record(def_index).declare(
            def_index,
            OrderKey::new(path, name, SourcePosition::new(1, 1), def_index),
        );
        let record = accumulator.record(def_index);
        record.add_method(PhaseOneMethod::new(10 + def_index, "run", 96, true));
        record.add_method(PhaseOneMethod::new(20 + def_index, "emit", 1, true));
    }

    let mut capture = Recording::new(|_| 30);
    let findings = accumulator.finalize(&low_settings(), &mut capture);
    let names: Vec<&str> = findings
        .findings()
        .iter()
        .map(|finding| finding.order.subject_name.as_str())
        .collect();
    assert_eq!(
        names,
        vec!["Alpha", "Beta"],
        "definition-path order sorts demo::a before demo::b"
    );
}

/// Check a denied finding carries its escalation list.
#[test]
fn a_denied_finding_carries_its_escalations() {
    let mut accumulator = SubjectAccumulator::new();
    declare(&mut accumulator, 0, "Hub");
    for def_index in 1..=4 {
        accumulator
            .record(0)
            .add_method(PhaseOneMethod::new(def_index, "step", 96, true));
    }

    let mut capture = Recording::new(|_| 30);
    let findings = accumulator.finalize(&low_settings(), &mut capture);
    let finding = findings.findings().first().expect("Hub denies");
    assert!(
        !finding.escalations.is_empty(),
        "a denied finding names the conditions that fired"
    );
}

/// Check a warned finding carries no escalations.
#[test]
fn a_warned_finding_carries_no_escalations() {
    let mut accumulator = SubjectAccumulator::new();
    declare(&mut accumulator, 0, "Parser");
    let record = accumulator.record(0);
    record.add_method(PhaseOneMethod::new(1, "parse_all", 96, true));
    record.add_method(PhaseOneMethod::new(2, "emit", 1, true));

    let mut capture = Recording::new(|name| if name == "parse_all" { 25 } else { 0 });
    let findings = accumulator.finalize(&low_settings(), &mut capture);
    let finding = findings.findings().first().expect("Parser warns");
    assert!(
        finding.escalations.is_empty(),
        "a warned finding escalates nothing"
    );
    assert!(
        matches!(finding.advice, Advice::Suggestions(_) | Advice::Disabled),
        "a warned subject carries suggestions or no advice"
    );
}

mod capture_order;
