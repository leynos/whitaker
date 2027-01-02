//! Tests for reportability and escalation selection.

use proptest::prelude::*;
use rstest::rstest;
use whitaker_common::brain_trait_metrics::{
    TraitMetrics,
    TraitMetricsBuilder,
    evaluation::{BrainTraitDisposition, BrainTraitThresholds, evaluate_brain_trait},
};

use super::{Escalation, escalations, reportability};
use crate::policy::{BrainTraitConfig, BrainTraitSettings};

/// Build settings after applying `configure` to the defaults.
fn settings_with(configure: impl FnOnce(&mut BrainTraitConfig)) -> BrainTraitSettings {
    let mut config = BrainTraitConfig::default();
    configure(&mut config);
    config.into_settings()
}

/// Build metrics with `required` required methods, `defaults` default methods
/// each of complexity `cc_each`, an associated type and an associated const.
pub(super) fn metrics(required: usize, defaults: usize, cc_each: usize) -> TraitMetrics {
    let mut builder = TraitMetricsBuilder::new("Subject");
    for index in 0..required {
        builder.add_required_method(format!("r{index}"));
    }
    for index in 0..defaults {
        builder.add_default_method(format!("d{index}"), cc_each, false);
    }
    builder.add_associated_type("Output");
    builder.add_associated_const("VERSION");
    builder.build()
}

/// Check the canonical mixed warning scenario warns.
#[test]
fn the_mixed_scenario_warns() {
    // 18 required + 2 defaults = 20 methods, CC 40 at the boundary.
    let settings = BrainTraitConfig::default().into_settings();
    let measured = metrics(18, 2, 20);
    assert_eq!(
        measured.required_method_count() + measured.default_method_count(),
        20,
        "the scenario's method count is pinned"
    );
    assert_eq!(
        measured.default_method_cc_sum(),
        40,
        "the scenario's CC sum is pinned"
    );
    assert_eq!(
        reportability(&measured, &settings),
        Some(BrainTraitDisposition::Warn),
        "the mixed scenario is the canonical warned trait"
    );
}

/// Check a near miss under both count thresholds reports nothing.
#[test]
fn the_near_miss_reports_nothing() {
    let settings = BrainTraitConfig::default().into_settings();
    // 19 methods with arbitrarily high complexity.
    let measured = metrics(17, 2, 500);
    assert!(
        reportability(&measured, &settings).is_none(),
        "one method short of methods_warn must not report regardless of complexity"
    );
}

/// Check a wide trait with no default complexity denies.
#[test]
fn the_wide_required_trait_denies() {
    let settings = BrainTraitConfig::default().into_settings();
    let measured = metrics(30, 0, 0);
    assert_eq!(
        reportability(&measured, &settings),
        Some(BrainTraitDisposition::Deny),
        "30 required methods reach methods_deny without any complexity"
    );
    assert_eq!(
        escalations(&measured, &settings.thresholds),
        vec![Escalation::Methods {
            threshold: 30,
            observed: 30,
        }],
        "the single deny condition fires at the boundary"
    );
}

/// Check a wide trait with complex defaults still denies, not warns.
#[test]
fn deny_supersedes_warn() {
    let settings = BrainTraitConfig::default().into_settings();
    let measured = metrics(18, 12, 10);
    assert_eq!(
        reportability(&measured, &settings),
        Some(BrainTraitDisposition::Deny),
        "reaching methods_deny denies regardless of the warn rule also holding"
    );
}

/// Check complexity alone never reports.
#[test]
fn complexity_alone_never_reports() {
    let settings = BrainTraitConfig::default().into_settings();
    // 19 methods, CC far above default_cc_warn.
    let measured = metrics(17, 2, 200);
    assert!(
        reportability(&measured, &settings).is_none(),
        "the warn rule is a conjunction, so high CC alone reports nothing"
    );
}

/// Check a method-less trait reports nothing under positive thresholds.
#[test]
fn a_method_less_trait_reports_nothing() {
    let settings = BrainTraitConfig::default().into_settings();
    let measured = metrics(0, 0, 0);
    assert!(
        reportability(&measured, &settings).is_none(),
        "an empty trait cannot reach any count threshold"
    );
}

/// Check zero thresholds make even a method-less trait deny.
#[test]
fn zero_deny_threshold_denies_a_method_less_trait() {
    let settings = settings_with(|config| {
        config.methods_deny = 0;
    });
    let measured = metrics(0, 0, 0);
    assert_eq!(
        reportability(&measured, &settings),
        Some(BrainTraitDisposition::Deny),
        "a zero deny threshold is satisfied by zero methods"
    );
}

/// Model the evaluator's disposition as a handwritten rule set.
fn model_disposition(
    metrics: &TraitMetrics,
    thresholds: &BrainTraitThresholds,
) -> BrainTraitDisposition {
    let methods = metrics.required_method_count() + metrics.default_method_count();
    if methods >= thresholds.methods_deny() {
        return BrainTraitDisposition::Deny;
    }
    if methods >= thresholds.methods_warn()
        && metrics.default_method_cc_sum() >= thresholds.default_cc_warn()
    {
        return BrainTraitDisposition::Warn;
    }
    BrainTraitDisposition::Pass
}

proptest! {
    /// Check the handwritten model and the shipped evaluator agree.
    #[test]
    fn evaluate_matches_model(
        required in 0usize..=40,
        defaults in 0usize..=40,
        cc_each in 0usize..=20,
    ) {
        let settings = BrainTraitConfig::default().into_settings();
        let measured = metrics(required, defaults, cc_each);
        prop_assert_eq!(
            evaluate_brain_trait(&measured, &settings.thresholds),
            model_disposition(&measured, &settings.thresholds),
            "the shipped evaluator must agree with the handwritten model",
        );
    }

    /// Check reportability matches the model across boundary thresholds too.
    #[test]
    fn reportability_matches_model_near_thresholds(
        required in 0usize..=40,
        defaults in 0usize..=40,
        cc_each in 0usize..=20,
        warn_boundary in 0u8..3,
        deny_boundary in 0u8..3,
        cc_boundary in 0u8..3,
    ) {
        let measured = metrics(required, defaults, cc_each);
        let methods = measured.required_method_count() + measured.default_method_count();
        let config = BrainTraitConfig {
            methods_warn: boundary(methods, warn_boundary),
            methods_deny: boundary(methods, deny_boundary),
            default_cc_warn: boundary(measured.default_method_cc_sum(), cc_boundary),
            ..BrainTraitConfig::default()
        }
        .into_settings();
        let expected = match model_disposition(&measured, &config.thresholds) {
            BrainTraitDisposition::Pass => None,
            disposition => Some(disposition),
        };
        prop_assert_eq!(
            reportability(&measured, &config),
            expected,
            "reportability must agree with the handwritten model",
        );
    }
}

/// Choose a threshold one below, at, or one above `measured`.
const fn boundary(measured: usize, choice: u8) -> usize {
    match choice {
        0 => measured.saturating_sub(1),
        1 => measured,
        _ => measured.saturating_add(1),
    }
}

/// Check the boundary settings produce all three dispositions.
#[rstest]
#[case::empty_strict(0, 1, None)]
#[case::pass(19, 40, None)]
#[case::warn(20, 40, Some(BrainTraitDisposition::Warn))]
#[case::deny(30, 0, Some(BrainTraitDisposition::Deny))]
fn boundary_dispositions(
    #[case] methods: usize,
    #[case] cc: usize,
    #[case] expected: Option<BrainTraitDisposition>,
) {
    let settings = BrainTraitConfig::default().into_settings();
    let measured = if methods == 0 {
        metrics(0, 0, 0)
    } else {
        metrics(methods - 1, 1, cc)
    };
    assert_eq!(
        reportability(&measured, &settings),
        expected,
        "reportability for {methods} methods and CC {cc}"
    );
}
