//! Tests for reportability (Decision 3) and escalation selection.

use proptest::prelude::*;
use rstest::rstest;
use whitaker_common::brain_type_metrics::{
    TypeMetrics,
    TypeMetricsBuilder,
    evaluation::{BrainTypeDisposition, BrainTypeThresholds, evaluate_brain_type},
};

use super::{Escalation, escalations, reportability};
use crate::policy::{BrainTypeConfig, BrainTypeSettings};

fn settings_with(configure: impl FnOnce(&mut BrainTypeConfig)) -> BrainTypeSettings {
    let mut config = BrainTypeConfig::default();
    configure(&mut config);
    config.into_settings()
}

fn metrics(ccs: &[usize], locs: &[usize], lcom4: usize) -> TypeMetrics {
    let mut builder = TypeMetricsBuilder::new("Subject", 25, 80);
    for (cc, loc) in ccs.iter().zip(locs) {
        builder.add_method("m", *cc, *loc);
    }
    builder.set_lcom4(lcom4);
    builder.set_foreign_reach(0);
    builder.build()
}

#[test]
fn the_parser_scenario_warns() {
    // WMC 74 >= 60, one brain method, LCOM4 2 >= 2, and no deny condition.
    let settings = BrainTypeConfig::default().into_settings();
    let measured = metrics(&[31, 20, 23], &[96, 10, 10], 2);
    assert_eq!(measured.wmc(), 74, "the scenario's arithmetic is pinned");
    assert_eq!(
        reportability(&measured, &settings),
        Some(BrainTypeDisposition::Warn),
        "Parser is the canonical warned subject"
    );
}

#[test]
fn the_colour_scenario_reports_nothing() {
    // Four tiny methods with LCOM4 4: only `LCOM4 >= 3` fires. Under Decision 3
    // that escalates a reportable subject; it does not create one.
    let settings = BrainTypeConfig::default().into_settings();
    let measured = metrics(&[2, 2, 2, 2], &[1, 1, 1, 1], 4);
    assert_eq!(measured.wmc(), 8, "the scenario's arithmetic is pinned");
    assert!(
        reportability(&measured, &settings).is_none(),
        "low cohesion alone must not report a type"
    );
}

#[test]
fn the_hub_scenario_denies_on_weighted_complexity() {
    let settings = BrainTypeConfig::default().into_settings();
    let measured = metrics(&[9; 12], &[10; 12], 1);
    assert_eq!(measured.wmc(), 108, "the scenario's arithmetic is pinned");
    assert_eq!(
        reportability(&measured, &settings),
        Some(BrainTypeDisposition::Deny),
        "twelve methods of complexity nine exceed the deny threshold"
    );
    assert_eq!(
        escalations(&measured, &settings.thresholds),
        vec![Escalation::Wmc {
            threshold: 100,
            observed: 108,
        }],
        "only the WMC condition fired"
    );
}

#[test]
fn the_engine_scenario_is_analysed_but_passes() {
    // WMC 99 < 100, one brain method, LCOM4 1 < 2: the warn rule fails on
    // cohesion and no deny condition holds.
    let settings = BrainTypeConfig::default().into_settings();
    let measured = metrics(&[30, 30, 20, 19], &[90, 10, 10, 10], 1);
    assert_eq!(measured.wmc(), 99, "the scenario's arithmetic is pinned");
    assert!(
        reportability(&measured, &settings).is_none(),
        "a cohesive, complex type is analysed but not reported"
    );
    assert!(
        escalations(&measured, &settings.thresholds).is_empty(),
        "a passing subject escalates nothing"
    );
}

#[test]
fn warn_never_fires_without_methods() {
    // Tripwire: `evaluate_brain_type` hard-codes `brain methods >= 1` in its
    // warn rule, so warn can never fire for a method-less type. If that ever
    // changes, the gate's leastness argument must change with it.
    let settings = settings_with(|config| {
        config.wmc_warn = 0;
        config.lcom4_warn = 0;
        config.wmc_deny = 1;
        config.brain_method_deny_count = 1;
        config.lcom4_deny = 1;
    });
    let measured = metrics(&[], &[], 0);
    assert_eq!(
        evaluate_brain_type(&measured, &settings.thresholds),
        BrainTypeDisposition::Pass,
        "the shipped evaluator must not warn for a method-less type"
    );
    assert_eq!(
        reportability(&measured, &settings),
        None,
        "no method can be a brain method, so warn cannot fire"
    );
}

/// Choose a threshold one below, at, or one above `measured`.
///
/// `0` selects `measured - 1` (saturating at zero), `1` selects `measured`
/// exactly, and `2` selects `measured + 1`, so the three sides of every
/// comparison are reachable, including the zero boundaries.
const fn boundary(measured: usize, choice: u8) -> usize {
    match choice {
        0 => measured.saturating_sub(1),
        1 => measured,
        _ => measured.saturating_add(1),
    }
}

/// The evaluator's disposition as a handwritten model states it.
///
/// This deliberately does not call `reportability` or the evaluator: it applies
/// the documented rules to the measured numbers, so the property below bridges
/// two independent formulations rather than comparing a function with itself.
fn model_evaluator_disposition(
    metrics: &TypeMetrics,
    thresholds: &BrainTypeThresholds,
) -> BrainTypeDisposition {
    let wmc = metrics.wmc();
    let brain_methods = metrics.brain_method_count();
    let lcom4 = metrics.lcom4();
    let denies = wmc >= thresholds.wmc_deny()
        || brain_methods >= thresholds.brain_method_deny_count()
        || lcom4 >= thresholds.lcom4_deny();
    let warns =
        wmc >= thresholds.wmc_warn() && brain_methods >= 1 && lcom4 >= thresholds.lcom4_warn();
    if denies {
        BrainTypeDisposition::Deny
    } else if warns {
        BrainTypeDisposition::Warn
    } else {
        BrainTypeDisposition::Pass
    }
}

/// Decision 3's reportability as a handwritten model states it.
///
/// Low cohesion alone is excluded, while a denial on WMC or brain-method count
/// still reports; when it reports, the disposition is the evaluator's.
fn model_reportability(
    metrics: &TypeMetrics,
    thresholds: &BrainTypeThresholds,
) -> Option<BrainTypeDisposition> {
    let wmc = metrics.wmc();
    let brain_methods = metrics.brain_method_count();
    let lcom4 = metrics.lcom4();
    let reports =
        (wmc >= thresholds.wmc_warn() && brain_methods >= 1 && lcom4 >= thresholds.lcom4_warn())
            || wmc >= thresholds.wmc_deny()
            || brain_methods >= thresholds.brain_method_deny_count();
    if !reports {
        return None;
    }
    Some(model_evaluator_disposition(metrics, thresholds))
}

proptest! {
    /// The handwritten model and the shipped evaluator agree on every subject.
    ///
    /// `reportability` decides from the documented conditions; this property
    /// restates those conditions over the measured numbers and checks both the
    /// evaluator and the policy wrapper against them.
    #[test]
    fn evaluate_matches_model(
        methods in prop::collection::vec((0usize..80, 1usize..=120), 0..=6),
        lcom4 in 0usize..=4,
    ) {
        let settings = BrainTypeConfig::default().into_settings();
        let complexities: Vec<usize> = methods.iter().map(|(cc, _)| *cc).collect();
        let line_counts: Vec<usize> = methods.iter().map(|(_, loc)| *loc).collect();
        let measured = metrics(&complexities, &line_counts, lcom4);

        prop_assert_eq!(
            evaluate_brain_type(&measured, &settings.thresholds),
            model_evaluator_disposition(&measured, &settings.thresholds),
        );
        prop_assert_eq!(
            reportability(&measured, &settings),
            model_reportability(&measured, &settings.thresholds),
        );
    }

    /// The same bridge with each threshold below, at or above its measured value.
    ///
    /// Every boundary is chosen independently, including zero, so the generated
    /// cases reach `Warn`, `Deny` and `Pass` rather than pinning every deny
    /// threshold above the subject.
    #[test]
    fn evaluate_matches_model_near_thresholds(
        methods in prop::collection::vec((0usize..40, 1usize..=100), 0..=6),
        lcom4 in 0usize..=4,
        wmc_warn_boundary in 0u8..3,
        wmc_deny_boundary in 0u8..3,
        lcom4_warn_boundary in 0u8..3,
        lcom4_deny_boundary in 0u8..3,
        brain_deny_boundary in 0u8..3,
    ) {
        let complexities: Vec<usize> = methods.iter().map(|(cc, _)| *cc).collect();
        let line_counts: Vec<usize> = methods.iter().map(|(_, loc)| *loc).collect();
        let measured = metrics(&complexities, &line_counts, lcom4);
        let settings = BrainTypeConfig {
            wmc_warn: boundary(measured.wmc(), wmc_warn_boundary),
            wmc_deny: boundary(measured.wmc(), wmc_deny_boundary),
            lcom4_warn: boundary(measured.lcom4(), lcom4_warn_boundary),
            lcom4_deny: boundary(measured.lcom4(), lcom4_deny_boundary),
            brain_method_deny_count: boundary(measured.brain_method_count(), brain_deny_boundary),
            ..BrainTypeConfig::default()
        }
        .into_settings();

        prop_assert_eq!(
            evaluate_brain_type(&measured, &settings.thresholds),
            model_evaluator_disposition(&measured, &settings.thresholds),
        );
        prop_assert_eq!(
            reportability(&measured, &settings),
            model_reportability(&measured, &settings.thresholds),
        );
    }

    /// The L2 witness is reported under the default thresholds.
    ///
    /// The proof's witness puts the WMC deny threshold on the first method and
    /// zero elsewhere, with LCOM4 1. This property holds the policy wrapper to
    /// the same construction: any admitted method count reports.
    #[test]
    fn l2_witness_is_reported(count in 1usize..=6) {
        let settings = BrainTypeConfig::default().into_settings();
        let mut complexities = vec![settings.thresholds.wmc_deny()];
        complexities.extend(std::iter::repeat_n(0, count - 1));
        // `metrics` builds with the shipped 25 CC / 80 line brain thresholds.
        let mut line_counts = vec![80];
        line_counts.extend(std::iter::repeat_n(1, count - 1));
        let measured = metrics(&complexities, &line_counts, 1);
        prop_assert!(
            reportability(&measured, &settings).is_some(),
            "the L2 witness with {count} methods must be reported",
        );
    }
}

#[rstest]
#[case::deny_on_wmc_only(
    &[50, 50],
    &[1, 1],
    1,
    vec![Escalation::Wmc { threshold: 100, observed: 100 }],
)]
#[case::deny_on_brain_methods_only(
    &[26, 26],
    &[81, 81],
    1,
    vec![Escalation::BrainMethods { threshold: 2, observed: 2 }],
)]
#[case::deny_on_lcom4_only(
    &[1, 1, 1, 1],
    &[1, 1, 1, 1],
    3,
    vec![Escalation::Lcom4 { threshold: 3, observed: 3 }],
)]
#[case::all_three(
    &[30, 30, 30, 30],
    &[90, 90, 90, 90],
    4,
    vec![
        Escalation::Wmc { threshold: 100, observed: 120 },
        Escalation::BrainMethods { threshold: 2, observed: 4 },
        Escalation::Lcom4 { threshold: 3, observed: 4 },
    ],
)]
fn escalation_selection_is_exact(
    #[case] ccs: &[usize],
    #[case] locs: &[usize],
    #[case] lcom4: usize,
    #[case] expected: Vec<Escalation>,
) {
    let settings = BrainTypeConfig::default().into_settings();
    let measured = metrics(ccs, locs, lcom4);
    assert_eq!(
        escalations(&measured, &settings.thresholds),
        expected,
        "the escalation list must name exactly the conditions that fired"
    );
}

#[rstest]
// Low cohesion alone (LCOM4 3, no brain method, low WMC) must not report.
#[case::lcom4_alone_reports_nothing(&[2, 2, 2], 3, None)]
// The warn rule is AND-based, so a cohesive type does not warn.
#[case::cohesive_complex_type_passes(&[30, 30, 20], 1, None)]
// A large LCOM4 escalates a subject the warn rule already reports.
#[case::lcom4_escalates_a_warned_subject(&[31, 25, 20], 3, Some(BrainTypeDisposition::Deny))]
// Warning needs all three warn conditions.
#[case::full_warn_rule(&[31, 20, 20], 2, Some(BrainTypeDisposition::Warn))]
fn reportability_matches_decision_three(
    #[case] ccs: &[usize],
    #[case] lcom4: usize,
    #[case] expected: Option<BrainTypeDisposition>,
) {
    let settings = BrainTypeConfig::default().into_settings();
    // One 96-line method makes the first CC a brain method when it reaches 25.
    let locs: Vec<usize> = std::iter::once(96)
        .chain(std::iter::repeat_n(10, ccs.len() - 1))
        .collect();
    let measured = metrics(ccs, &locs, lcom4);
    assert_eq!(
        reportability(&measured, &settings),
        expected,
        "reportability for WMC={} LCOM4={lcom4}",
        measured.wmc()
    );
}

proptest! {
    /// A *reported* subject's escalation list is non-empty exactly when denied.
    ///
    /// Scoped to reported subjects because `lcom4_deny` alone is a deny
    /// condition that Decision 3 does not let create a finding: such a subject
    /// is dropped, so it has no finding whose note could carry the escalation.
    #[test]
    fn escalation_note_iff_deny(
        ccs in prop::collection::vec(0usize..=40, 0..=6),
        locs in prop::collection::vec(0usize..=100, 0..=6),
        lcom4 in 0usize..=6,
    ) {
        let settings = BrainTypeConfig::default().into_settings();
        let count = ccs.len().min(locs.len());
        let paired_ccs = ccs.get(..count).unwrap_or(&ccs);
        let paired_locs = locs.get(..count).unwrap_or(&locs);
        let measured = metrics(paired_ccs, paired_locs, lcom4);
        let disposition = reportability(&measured, &settings);
        let fired = escalations(&measured, &settings.thresholds);

        if let Some(reported) = disposition {
            prop_assert_eq!(
                !fired.is_empty(),
                reported == BrainTypeDisposition::Deny,
                "a reported subject escalates iff its disposition is deny",
            );
        }
    }
}
