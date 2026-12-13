//! Tests for the gate: its truth table, its leastness, and its relationship to
//! the reportability rule it must never under-approximate.

use proptest::prelude::*;
use rstest::rstest;
use whitaker_common::{
    brain_type_metrics::{TypeMetricsBuilder, evaluation::BrainTypeThresholdsBuilder},
    lcom4::{MethodInfo, cohesion_components},
};

use super::{GateInputs, admits};
use crate::policy::{BrainTypeConfig, escalations, reportability};

const DENY: GateInputs = GateInputs {
    wmc_deny: 100,
    brain_method_deny_count: 2,
};

/// Check the gate's truth table over the deny thresholds and method counts.
#[rstest]
#[case::one_method(DENY, 1, true)]
#[case::two_methods(DENY, 2, true)]
#[case::many_methods(DENY, 7, true)]
#[case::no_methods(DENY, 0, false)]
#[case::zero_wmc_deny(
    GateInputs { wmc_deny: 0, brain_method_deny_count: 2 },
    0,
    true,
)]
#[case::zero_brain_deny(
    GateInputs { wmc_deny: 100, brain_method_deny_count: 0 },
    0,
    true,
)]
#[case::both_zero(
    GateInputs { wmc_deny: 0, brain_method_deny_count: 0 },
    0,
    true,
)]
#[case::max_thresholds(
    GateInputs { wmc_deny: usize::MAX, brain_method_deny_count: usize::MAX },
    0,
    false,
)]
#[case::max_thresholds_with_methods(
    GateInputs { wmc_deny: usize::MAX, brain_method_deny_count: usize::MAX },
    2,
    true,
)]
fn admits_truth_table(#[case] inputs: GateInputs, #[case] n: usize, #[case] expected: bool) {
    assert_eq!(
        admits(inputs, n),
        expected,
        "admits({inputs:?}, {n}) should be {expected}"
    );
}

/// Check `GateInputs::from_thresholds` reads only the deny values.
#[test]
fn from_thresholds_reads_only_the_deny_values() {
    let thresholds = BrainTypeThresholdsBuilder::new()
        .wmc_warn(1)
        .wmc_deny(2)
        .lcom4_warn(3)
        .lcom4_deny(4)
        .brain_method_deny_count(5)
        .build();
    assert_eq!(
        GateInputs::from_thresholds(&thresholds),
        GateInputs {
            wmc_deny: 2,
            brain_method_deny_count: 5,
        },
        "the gate reads the deny thresholds only"
    );
}

/// Check the shipped component count obeys the gate's LCOM4 bounds.
#[test]
fn lcom4_bounds_hold_for_the_shipped_component_count() {
    // A-1: zero for an empty slice, and within 1..=n otherwise. The Verus proof
    // relies on this, so the axiom is itself tested.
    assert_eq!(
        cohesion_components(&[]),
        0,
        "an empty slice has no components"
    );

    let methods = vec![
        MethodInfo::new(
            "a",
            std::collections::BTreeSet::from([String::from("x")]),
            std::collections::BTreeSet::new(),
        ),
        MethodInfo::new(
            "b",
            std::collections::BTreeSet::from([String::from("y")]),
            std::collections::BTreeSet::new(),
        ),
    ];
    let components = cohesion_components(&methods);
    assert!(
        (1..=methods.len()).contains(&components),
        "LCOM4 must lie within 1..={} but was {components}",
        methods.len()
    );
}

/// Build the metrics an admitted subject could plausibly produce.
fn metrics_with(
    wmc_per_method: usize,
    methods: usize,
    loc: usize,
    lcom4: usize,
) -> whitaker_common::brain_type_metrics::TypeMetrics {
    let mut builder = TypeMetricsBuilder::new("Subject", 25, 80);
    for _ in 0..methods {
        builder.add_method("m", wmc_per_method, loc);
    }
    builder.set_lcom4(lcom4);
    builder.set_foreign_reach(0);
    builder.build()
}

/// Check the L2 witness for a single method is reportable.
#[test]
fn l2_witness_is_reported_for_one_method() {
    // L2: for an admitted subject with at least one method there is always a
    // deep result that is reportable. The witness sets the first method's CC to
    // the deny threshold.
    let settings = BrainTypeConfig::default().into_settings();
    let witness = metrics_with(settings.thresholds.wmc_deny(), 1, 1, 1);
    assert!(
        reportability(&witness, &settings).is_some(),
        "a single method at the WMC deny threshold must be reportable"
    );
}

/// Check a zero deny threshold makes a method-less subject reportable.
#[test]
fn l2_witness_is_reported_for_zero_methods_under_a_zero_threshold() {
    let config = BrainTypeConfig {
        wmc_deny: 0,
        ..BrainTypeConfig::default()
    };
    let settings = config.into_settings();
    let witness = metrics_with(0, 0, 1, 0);
    assert!(
        reportability(&witness, &settings).is_some(),
        "zero WMC meets a zero deny threshold"
    );
    assert_eq!(
        escalations(&witness, &settings.thresholds).len(),
        1,
        "the zero WMC threshold is the only condition that fires"
    );
}

proptest! {
    /// The gate is sound: an excluded subject is never reportable.
    ///
    /// The generated metrics cover the whole reachable space of phase two,
    /// including a zero method count and a zero deny threshold.
    #[test]
    fn excluded_subjects_never_report(
        wmc_warn in 0usize..=4,
        wmc_deny in 0usize..=4,
        lcom4_warn in 0usize..=4,
        lcom4_deny in 0usize..=4,
        brain_method_deny_count in 0usize..=4,
        method_count in prop_oneof![1 => Just(0usize), 2 => 1usize..=6],
        cc in 0usize..=40,
        loc in 0usize..=100,
        lcom4 in 0usize..=4,
    ) {
        let config = BrainTypeConfig {
            wmc_warn,
            wmc_deny,
            lcom4_warn,
            lcom4_deny,
            brain_method_deny_count,
            ..BrainTypeConfig::default()
        };
        let settings = config.into_settings();
        let gate = GateInputs::from_thresholds(&settings.thresholds);

        let mut builder = TypeMetricsBuilder::new("Subject", 25, 80);
        for _ in 0..method_count {
            builder.add_method("m", cc, loc);
        }
        builder.set_lcom4(lcom4);
        builder.set_foreign_reach(0);
        let metrics = builder.build();

        if !admits(gate, method_count) {
            prop_assert!(
                reportability(&metrics, &settings).is_none(),
                "gate excluded {} methods but the subject was reportable",
                method_count,
            );
        }
    }
}
