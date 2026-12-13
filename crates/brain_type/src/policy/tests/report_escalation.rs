//! Tests for exact escalation selection.
//!
//! VP-X requires an exact row for every combination of deny conditions: a
//! subject that fires two conditions must name both, in the documented order.

use rstest::rstest;

use super::{Escalation, escalations, tests::metrics};
use crate::policy::BrainTypeConfig;

/// Check the escalation list names exactly the deny conditions that fired.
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
#[case::wmc_and_lcom4(
    &[24, 24, 24, 24, 24],
    &[10, 10, 10, 10, 10],
    3,
    vec![
        Escalation::Wmc { threshold: 100, observed: 120 },
        Escalation::Lcom4 { threshold: 3, observed: 3 },
    ],
)]
#[case::wmc_exactly_at_deny_and_lcom4(
    &[25, 25, 25, 25],
    &[10, 10, 10, 10],
    3,
    vec![
        Escalation::Wmc { threshold: 100, observed: 100 },
        Escalation::Lcom4 { threshold: 3, observed: 3 },
    ],
)]
#[case::wmc_and_brain_methods(
    &[30, 30, 30, 30],
    &[90, 90, 90, 90],
    1,
    vec![
        Escalation::Wmc { threshold: 100, observed: 120 },
        Escalation::BrainMethods { threshold: 2, observed: 4 },
    ],
)]
#[case::brain_methods_and_lcom4(
    &[30, 30],
    &[90, 90],
    3,
    vec![
        Escalation::BrainMethods { threshold: 2, observed: 2 },
        Escalation::Lcom4 { threshold: 3, observed: 3 },
    ],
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
