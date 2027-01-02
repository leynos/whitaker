//! Field-level checks stated with googletest matchers.
//!
//! Complete ordered results are compared with `pretty_assertions` in the
//! sibling modules; these tests pin individual fields so a failed matcher names
//! the field and value that disagreed.

use googletest::prelude::*;
use whitaker_common::brain_trait_metrics::{
    TraitMetricsBuilder,
    evaluation::BrainTraitDisposition,
};

use crate::policy::{
    Advice,
    BrainTraitConfig,
    BrainTraitFinding,
    Escalation,
    FindingParts,
    OrderKey,
    SourcePosition,
    escalations,
    reportability,
};

/// Build a mixed trait with the given required and default counts and CC.
fn metrics(required: usize, defaults: usize, cc_each: usize) -> TraitMetricsBuilder {
    let mut builder = TraitMetricsBuilder::new("Parser");
    for index in 0..required {
        builder.add_required_method(format!("r{index}"));
    }
    for index in 0..defaults {
        builder.add_default_method(format!("d{index}"), cc_each, false);
    }
    builder
}

/// Verify the warning disposition and measured fields for the mixed case.
#[gtest]
fn mixed_warning_fields() {
    let settings = BrainTraitConfig::default().into_settings();
    let measured = metrics(18, 2, 20).build();
    let disposition = reportability(&measured, &settings);

    assert_that!(
        disposition,
        eq(Some(BrainTraitDisposition::Warn)),
        "the mixed trait should warn"
    );
    assert_that!(
        measured.required_method_count(),
        eq(18),
        "the mixed trait should have 18 required methods"
    );
    assert_that!(
        measured.default_method_count(),
        eq(2),
        "the mixed trait should have 2 default methods"
    );
    assert_that!(
        measured.default_method_cc_sum(),
        eq(40),
        "the default method CC sum should be 40"
    );
    assert_that!(
        measured.implementor_burden(),
        eq(18),
        "the implementor burden should equal the required count"
    );
}

/// Verify escalation fields for the denied trait.
#[gtest]
fn denied_escalation_fields() {
    let settings = BrainTraitConfig::default().into_settings();
    let measured = metrics(30, 0, 0).build();
    let fired = escalations(&measured, &settings.thresholds);

    assert_that!(
        fired.len(),
        eq(1),
        "thirty methods should fire exactly one escalation"
    );
    assert_that!(
        fired.first(),
        some(eq(&Escalation::Methods {
            threshold: 30,
            observed: 30,
        })),
        "the escalation should name the deny boundary"
    );
}

/// Verify a finding's order and handle fields survive construction.
#[gtest]
fn finding_fields() {
    let finding = BrainTraitFinding::new(FindingParts {
        handle: 42_u32,
        order: OrderKey::new("demo::Parser", "Parser", SourcePosition::new(2, 12), 7),
        metrics: metrics(18, 2, 20).build(),
        disposition: BrainTraitDisposition::Warn,
        escalations: Vec::new(),
        advice: Advice::Disabled,
    });

    assert_that!(finding.handle, eq(42), "the finding keeps its handle");
    assert_that!(
        finding.order.subject_name,
        eq("Parser"),
        "the order keeps the subject name"
    );
    assert_that!(
        finding.order.position.line,
        eq(2),
        "the order keeps the start line"
    );
    assert_that!(
        finding.order.position.column,
        eq(12),
        "the order keeps the start column"
    );
    assert_that!(
        finding.order.def_index,
        eq(7),
        "the order keeps the local definition index"
    );
}
