//! Tests for phase-one collection, the port contract (VP-9 and VP-R), and
//! deterministic finalization (VP-4).

use pretty_assertions::assert_eq;
use whitaker_common::{
    brain_trait_metrics::evaluation::BrainTraitDisposition,
    brain_type_metrics::ForeignReferenceSet,
    decomposition_advice::MethodProfileBuilder,
};

use super::SubjectAccumulator;
use crate::policy::{
    BrainTraitConfig,
    BrainTraitSettings,
    CapturedMethod,
    DeepCapture,
    OrderKey,
    PhaseOneItem,
    SourcePosition,
};

/// A capture that records what it was asked for and returns a fixed profile.
pub(super) struct Recording {
    seen: Vec<(u32, String)>,
    call_count: usize,
    complexity: fn(&str) -> usize,
}

impl Recording {
    /// Create a capture that reports the supplied complexity function.
    pub(super) fn new(complexity: fn(&str) -> usize) -> Self {
        Self {
            seen: Vec::new(),
            call_count: 0,
            complexity,
        }
    }
}

impl DeepCapture<u32> for Recording {
    /// Capture the method, counting the call and recording its name.
    fn capture_method(
        &mut self,
        _subject: &u32,
        item: &PhaseOneItem,
        _foreign: &mut ForeignReferenceSet,
    ) -> CapturedMethod {
        self.call_count += 1;
        self.seen.push((item.def_index, item.name.clone()));

        let mut profile = MethodProfileBuilder::new(item.name.clone());
        profile.record_accessed_field(item.name.clone());

        CapturedMethod::new((self.complexity)(&item.name), profile.build())
    }
}

/// Return settings low enough to report small fixtures.
pub(super) fn low_settings() -> BrainTraitSettings {
    BrainTraitConfig {
        methods_warn: 3,
        methods_deny: 6,
        default_cc_warn: 4,
        ..BrainTraitConfig::default()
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
        record.add_item(PhaseOneItem::default_method(3, "reset", 4));
        record.add_item(PhaseOneItem::default_method(1, "parse_all", 96));
        record.add_item(PhaseOneItem::default_method(2, "emit", 10));
    }

    let mut capture = Recording::new(|_| 30);
    let findings = accumulator.finalize(&low_settings(), &mut capture);
    drop(findings);

    let order: Vec<u32> = capture
        .seen
        .iter()
        .map(|(def_index, _)| *def_index)
        .collect();
    assert_eq!(
        order,
        vec![1, 2, 3],
        "methods reach the port in definition-index order"
    );
    assert_eq!(capture.call_count, 3, "one call per recorded method");
}

/// Check required methods are captured for profiles but contribute zero CC.
#[test]
fn required_methods_get_profiles_but_zero_complexity() {
    let mut accumulator = SubjectAccumulator::new();
    declare(&mut accumulator, 0, "Wide");
    let record = accumulator.record(0);
    record.add_item(PhaseOneItem::required_method(1, "a"));
    record.add_item(PhaseOneItem::required_method(2, "b"));
    record.add_item(PhaseOneItem::default_method(3, "c", 5));

    // The fake would report 50 for every method, including required ones.
    let mut capture = Recording::new(|_| 50);
    let findings = accumulator.finalize(&low_settings(), &mut capture);

    let finding = findings.findings().first().expect("Wide warns");
    assert_eq!(
        finding.metrics.required_method_count(),
        2,
        "both required methods are recorded"
    );
    assert_eq!(
        finding.metrics.default_method_count(),
        1,
        "the default method is recorded"
    );
    assert_eq!(
        finding.metrics.default_method_cc_sum(),
        50,
        "only the default method's complexity contributes"
    );
    assert_eq!(
        finding.metrics.implementor_burden(),
        2,
        "implementor burden equals the required count"
    );
    assert_eq!(
        finding.metrics.total_item_count(),
        3,
        "all three methods are counted as items"
    );
}

/// Check associated items change only item totals.
#[test]
fn associated_items_change_only_item_totals() {
    let mut accumulator = SubjectAccumulator::new();
    declare(&mut accumulator, 0, "Mixed");
    let record = accumulator.record(0);
    for index in 0..19 {
        record.add_item(PhaseOneItem::required_method(index, format!("m{index}")));
    }
    record.add_item(PhaseOneItem::default_method(20, "heavy", 3));

    let without = accumulator.clone();
    let mut with = accumulator;
    with.record(0)
        .add_item(PhaseOneItem::associated_type(21, "Output"));
    with.record(0)
        .add_item(PhaseOneItem::associated_const(22, "VERSION"));

    let mut capture = Recording::new(|_| 20);
    let baseline = without.finalize(&low_settings(), &mut capture);
    let extended = with.finalize(&low_settings(), &mut capture);

    let baseline_finding = baseline.findings().first().expect("baseline warns");
    let extended_finding = extended.findings().first().expect("extended warns");
    assert_eq!(
        baseline_finding.metrics.total_item_count() + 2,
        extended_finding.metrics.total_item_count(),
        "only the item count changes"
    );
    assert_eq!(
        baseline_finding.disposition, extended_finding.disposition,
        "the disposition is unchanged by associated items"
    );
    assert_eq!(
        baseline_finding.metrics.default_method_cc_sum(),
        extended_finding.metrics.default_method_cc_sum(),
        "CC is unchanged by associated items"
    );
}

/// Check generated items are excluded from every metric and never captured.
#[test]
fn generated_items_are_excluded() {
    let mut accumulator = SubjectAccumulator::new();
    declare(&mut accumulator, 0, "Generated");
    {
        let record = accumulator.record(0);
        record.add_item(PhaseOneItem::default_method(1, "authored_a", 2));
        record.add_item(PhaseOneItem::default_method(2, "authored_b", 2));
        record.add_item(PhaseOneItem::default_method(3, "authored_c", 2));
        record.add_item(PhaseOneItem::default_method(4, "generated", 100).generated());
        record.add_item(PhaseOneItem::required_method(5, "also_generated").generated());
        record.add_item(PhaseOneItem::associated_type(6, "Output").generated());
        record.add_item(PhaseOneItem::associated_const(7, "VERSION").generated());
    }

    let mut capture = Recording::new(|name| if name == "generated" { 100 } else { 10 });
    let findings = accumulator.finalize(&low_settings(), &mut capture);
    let finding = findings
        .findings()
        .first()
        .expect("three authored methods warn");
    assert_eq!(
        capture.call_count, 3,
        "generated methods never reach the port"
    );
    assert_eq!(
        finding.metrics.required_method_count(),
        0,
        "the generated required method is excluded"
    );
    assert_eq!(
        finding.metrics.default_method_count(),
        3,
        "only authored defaults are counted"
    );
    assert_eq!(
        finding.metrics.total_item_count(),
        3,
        "generated associated items are excluded from the item count"
    );
    assert_eq!(
        finding.metrics.default_method_cc_sum(),
        30,
        "the generated default's complexity is excluded"
    );
}

/// Check findings are sorted by definition path, not capture order.
#[test]
fn findings_come_out_in_definition_path_order() {
    let mut accumulator = SubjectAccumulator::new();
    for (def_index, name) in [(0, "Beta"), (1, "Alpha")] {
        let path = format!("demo::{}::{name}", name.to_lowercase());
        accumulator.record(def_index).declare(
            def_index,
            OrderKey::new(path, name, SourcePosition::new(1, 1), def_index),
        );
        let record = accumulator.record(def_index);
        record.add_item(PhaseOneItem::default_method(10 + def_index, "a", 2));
        record.add_item(PhaseOneItem::default_method(20 + def_index, "b", 2));
        record.add_item(PhaseOneItem::default_method(30 + def_index, "c", 2));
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

/// Check equal trait names in different modules order by their paths.
#[test]
fn equal_names_in_different_modules_order_by_path() {
    let mut accumulator = SubjectAccumulator::new();
    accumulator.record(0).declare(
        0,
        OrderKey::new("demo::b::Parser", "Parser", SourcePosition::new(1, 1), 0),
    );
    accumulator.record(1).declare(
        1,
        OrderKey::new("demo::a::Parser", "Parser", SourcePosition::new(1, 1), 1),
    );
    for def_index in 0..=1 {
        let record = accumulator.record(def_index);
        for item in 0..3 {
            record.add_item(PhaseOneItem::default_method(
                10 * def_index + item,
                format!("m{item}"),
                2,
            ));
        }
    }

    let mut capture = Recording::new(|_| 30);
    let findings = accumulator.finalize(&low_settings(), &mut capture);
    let paths: Vec<&str> = findings
        .findings()
        .iter()
        .map(|finding| finding.order.def_path.as_str())
        .collect();
    assert_eq!(
        paths,
        vec!["demo::a::Parser", "demo::b::Parser"],
        "equal names order by module path"
    );
}

/// Check a warned finding has the expected disposition value.
#[test]
fn a_warned_finding_carries_the_warn_disposition() {
    let mut accumulator = SubjectAccumulator::new();
    declare(&mut accumulator, 0, "Parser");
    let record = accumulator.record(0);
    record.add_item(PhaseOneItem::required_method(1, "a"));
    record.add_item(PhaseOneItem::required_method(2, "b"));
    record.add_item(PhaseOneItem::default_method(3, "heavy", 5));

    let mut capture = Recording::new(|name| if name == "heavy" { 20 } else { 0 });
    let findings = accumulator.finalize(&low_settings(), &mut capture);
    let finding = findings.findings().first().expect("Parser warns");
    assert_eq!(
        finding.disposition,
        BrainTraitDisposition::Warn,
        "a warned trait carries the warn disposition"
    );
}

mod accumulator_lifecycle;
mod capture_order;
