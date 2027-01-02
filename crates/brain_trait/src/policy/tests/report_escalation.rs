//! Tests for escalation selection and rendering.

use rstest::rstest;

use super::{Escalation, escalations};
use crate::policy::BrainTraitConfig;

/// Check a single deny boundary fires one escalation with observed and threshold.
#[test]
fn deny_boundary_fires_one_method_escalation() {
    let settings = BrainTraitConfig::default().into_settings();
    let mut builder = whitaker_common::brain_trait_metrics::TraitMetricsBuilder::new("Hub");
    for index in 0..30 {
        builder.add_required_method(format!("m{index}"));
    }
    let fired = escalations(&builder.build(), &settings.thresholds);
    assert_eq!(
        fired,
        vec![Escalation::Methods {
            threshold: 30,
            observed: 30,
        }],
        "thirty methods is the boundary of the default deny threshold"
    );
}

/// Check a trait below the deny threshold fires no escalation.
#[test]
fn below_deny_fires_no_escalation() {
    let settings = BrainTraitConfig::default().into_settings();
    let mut builder = whitaker_common::brain_trait_metrics::TraitMetricsBuilder::new("Warned");
    for index in 0..20 {
        builder.add_required_method(format!("m{index}"));
    }
    assert!(
        escalations(&builder.build(), &settings.thresholds).is_empty(),
        "twenty methods warns but does not escalate"
    );
}

/// Check the description renders the observed and configured values.
#[rstest]
#[case(30, 30, "30 methods >= 30")]
#[case(31, 30, "31 methods >= 30")]
#[case(10, 5, "10 methods >= 5")]
fn describe_renders_observed_and_threshold(
    #[case] observed: usize,
    #[case] threshold: usize,
    #[case] expected: &str,
) {
    assert_eq!(
        Escalation::Methods {
            threshold,
            observed
        }
        .describe(),
        expected,
        "the description should be {expected}"
    );
}
