//! Tests for the gate: its truth table, its bridge to the shipped evaluator,
//! and the Verus mirror's boundary cases.

use proptest::prelude::*;
use rstest::rstest;
use whitaker_common::brain_trait_metrics::{
    TraitMetricsBuilder,
    evaluation::{BrainTraitDisposition, BrainTraitThresholdsBuilder, evaluate_brain_trait},
};

use super::{GateInputs, admits};
use crate::policy::{BrainTraitConfig, reportability};

const DEFAULTS: GateInputs = GateInputs {
    methods_warn: 20,
    methods_deny: 30,
};

/// Check the gate's truth table over the count thresholds.
#[rstest]
#[case::below_both(DEFAULTS, 19, false)]
#[case::at_warn(DEFAULTS, 20, true)]
#[case::between(DEFAULTS, 29, true)]
#[case::at_deny(DEFAULTS, 30, true)]
#[case::many(DEFAULTS, 31, true)]
#[case::zero_everything(GateInputs { methods_warn: 0, methods_deny: 0 }, 0, true)]
#[case::zero_warn(GateInputs { methods_warn: 0, methods_deny: 30 }, 0, true)]
#[case::zero_deny(GateInputs { methods_warn: 20, methods_deny: 0 }, 0, true)]
#[case::reversed_below_deny(
    GateInputs { methods_warn: 40, methods_deny: 10 },
    9,
    false,
)]
#[case::reversed_at_deny(
    GateInputs { methods_warn: 40, methods_deny: 10 },
    10,
    true,
)]
#[case::max_thresholds(
    GateInputs { methods_warn: usize::MAX, methods_deny: usize::MAX },
    0,
    false,
)]
#[case::max_thresholds_at_boundary(
    GateInputs { methods_warn: usize::MAX, methods_deny: usize::MAX },
    usize::MAX,
    true,
)]
fn admits_truth_table(#[case] inputs: GateInputs, #[case] count: usize, #[case] expected: bool) {
    assert_eq!(
        admits(inputs, count),
        expected,
        "admits({inputs:?}, {count}) should be {expected}"
    );
}

/// Check `GateInputs::from_thresholds` reads only the count values.
#[test]
fn from_thresholds_reads_only_the_count_values() {
    let thresholds = BrainTraitThresholdsBuilder::new()
        .methods_warn(21)
        .methods_deny(31)
        .default_cc_warn(41)
        .build();
    assert_eq!(
        GateInputs::from_thresholds(&thresholds),
        GateInputs {
            methods_warn: 21,
            methods_deny: 31,
        },
        "the gate reads the count thresholds only"
    );
}

/// Build metrics with exactly `methods` total methods and default CC sum `cc`.
///
/// When `methods` is zero the complexity sum is necessarily zero, because no
/// default method exists to carry it.
fn metrics(methods: usize, cc: usize) -> whitaker_common::brain_trait_metrics::TraitMetrics {
    let mut builder = TraitMetricsBuilder::new("Subject");
    if methods == 0 {
        return builder.build();
    }
    for index in 0..(methods - 1) {
        builder.add_required_method(format!("m{index}"));
    }
    builder.add_default_method("default", cc, false);
    builder.build()
}

/// Verify the exact (m, c) boundary table from the `ExecPlan`.
#[rstest]
#[case::below_warn(19, 40, None)]
#[case::warn_count_below_cc(20, 39, None)]
#[case::warn_boundary(20, 40, Some(BrainTraitDisposition::Warn))]
#[case::below_deny(29, 0, None)]
#[case::deny_boundary_no_cc(30, 0, Some(BrainTraitDisposition::Deny))]
#[case::deny_boundary_with_cc(30, 40, Some(BrainTraitDisposition::Deny))]
fn boundary_table(
    #[case] total_methods: usize,
    #[case] cc: usize,
    #[case] expected: Option<BrainTraitDisposition>,
) {
    let settings = BrainTraitConfig::default().into_settings();
    let measured = metrics(total_methods, cc);
    let actual = reportability(&measured, &settings);
    assert_eq!(
        actual, expected,
        "reportability for methods={total_methods}, cc={cc} should be {expected:?}"
    );
}

/// The shipped evaluator agrees with the boundary table's dispositions.
#[rstest]
#[case::pass(19, 40, BrainTraitDisposition::Pass)]
#[case::warn(20, 40, BrainTraitDisposition::Warn)]
#[case::deny(30, 0, BrainTraitDisposition::Deny)]
fn shipped_evaluator_agrees(
    #[case] total_methods: usize,
    #[case] cc: usize,
    #[case] expected: BrainTraitDisposition,
) {
    let thresholds = BrainTraitThresholdsBuilder::new().build();
    let measured = metrics(total_methods, cc);
    assert_eq!(
        evaluate_brain_trait(&measured, &thresholds),
        expected,
        "the shipped evaluator should return {expected:?}"
    );
}

proptest! {
    /// The gate is sound: an excluded trait reports nothing for any CC sum.
    #[test]
    fn excluded_subjects_never_report(
        methods_warn in 0usize..=4,
        methods_deny in 0usize..=4,
        default_cc_warn in 0usize..=4,
        method_count in prop_oneof![1 => Just(0usize), 2 => 1usize..=6],
        cc_sum in 0usize..=40,
    ) {
        let settings = BrainTraitConfig {
            methods_warn,
            methods_deny,
            default_cc_warn,
            ..BrainTraitConfig::default()
        }
        .into_settings();
        let gate = GateInputs::from_thresholds(&settings.thresholds);

        let measured = metrics(method_count, cc_sum);
        if !admits(gate, method_count) {
            prop_assert_eq!(
                reportability(&measured, &settings),
                None,
                "the gate excluded {} methods but the trait reported",
                method_count,
            );
        }
    }

    /// Gated evaluation equals unconditional evaluation for every input.
    #[test]
    fn gated_evaluation_equals_unconditional(
        methods_warn in 0usize..=4,
        methods_deny in 0usize..=4,
        default_cc_warn in 0usize..=4,
        method_count in 0usize..=6,
        cc_sum in 0usize..=40,
    ) {
        let thresholds = BrainTraitThresholdsBuilder::new()
            .methods_warn(methods_warn)
            .methods_deny(methods_deny)
            .default_cc_warn(default_cc_warn)
            .build();
        let gate = GateInputs::from_thresholds(&thresholds);
        let measured = metrics(method_count, cc_sum);

        let gated = if admits(gate, method_count) {
            evaluate_brain_trait(&measured, &thresholds)
        } else {
            BrainTraitDisposition::Pass
        };
        prop_assert_eq!(
            gated,
            evaluate_brain_trait(&measured, &thresholds),
            "gated evaluation must equal unconditional evaluation",
        );
    }
}
