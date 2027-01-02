//! Exhaustive tests for the report decision table.
//!
//! `RD-1`: a finding is produced exactly for a dead-code suppression, a
//! placement that governs a support module, and an authored origin. The whole
//! domain has 3 suppression states (none, `dead_code`, `unused`), 3 placements,
//! and 2 origins, so the table below enumerates it completely.

use rstest::rstest;

use super::{Finding, Placement, should_report};
use crate::{
    node_origin::NodeOrigin,
    test_support_dead_code::suppression::{
        DeadCodeCoverage,
        DeadCodeSuppression,
        LintLevel,
        LintLevelAttribute,
        SuppressingLevel,
        dead_code_suppression,
    },
};

/// The suppression states the table draws from.
fn suppressions() -> Vec<Option<DeadCodeSuppression>> {
    let dead_code = LintLevelAttribute::new(LintLevel::Allow, [String::from("dead_code")]);
    let unused = LintLevelAttribute::new(LintLevel::Expect, [String::from("unused")]);
    vec![
        None,
        dead_code_suppression(&dead_code),
        dead_code_suppression(&unused),
    ]
}

/// The placements the table draws from.
const PLACEMENTS: [Placement; 3] = [
    Placement::HarnessLocal,
    Placement::InSupport,
    Placement::Dominating,
];

/// The origins the table draws from.
const ORIGINS: [NodeOrigin; 2] = [NodeOrigin::Authored, NodeOrigin::Generated];

/// The expected decision, stated independently of the implementation.
fn specified(
    suppression: Option<&DeadCodeSuppression>,
    placement: Placement,
    origin: NodeOrigin,
) -> bool {
    suppression.is_some()
        && matches!(placement, Placement::InSupport | Placement::Dominating)
        && origin == NodeOrigin::Authored
}

#[test]
fn the_decision_table_matches_the_specification_for_every_input() {
    let mut reported = 0_u32;
    let mut silent = 0_u32;
    for suppression in suppressions() {
        for placement in PLACEMENTS {
            for origin in ORIGINS {
                let expected = specified(suppression.as_ref(), placement, origin);
                let actual = should_report(suppression.clone(), placement, origin).is_some();
                assert_eq!(
                    actual, expected,
                    "suppression={suppression:?}, placement={placement:?}, origin={origin:?}"
                );
                reported += u32::from(actual);
                silent += u32::from(!actual);
            }
        }
    }
    assert_eq!(
        (reported, silent),
        (4, 14),
        "the table must have both outcomes represented"
    );
}

/// The finding carries the suppression's coverage, level, and placement.
#[test]
fn a_finding_carries_the_inputs() {
    let attribute = LintLevelAttribute::new(
        LintLevel::Expect,
        [String::from("unused_tuple_struct_fields")],
    );
    let suppression = dead_code_suppression(&attribute).expect("the attribute suppresses");
    let finding = should_report(
        Some(suppression.clone()),
        Placement::Dominating,
        NodeOrigin::Authored,
    )
    .expect("a dominating authored suppression should be reported");
    assert_eq!(
        finding,
        Finding {
            suppression: suppression.clone(),
            placement: Placement::Dominating,
        },
        "the finding should carry the suppression and placement it was given"
    );
    assert_eq!(
        suppression.coverage(),
        DeadCodeCoverage::RenamedAlias,
        "the renamed alias should be reported as its own coverage"
    );
    assert_eq!(
        suppression.level(),
        SuppressingLevel::Expect,
        "the level should be preserved in the finding"
    );
}

/// `RD-1` as an `rstest` table over the full finite domain.
#[rstest]
#[case(None, Placement::InSupport, NodeOrigin::Authored, false)]
#[case(None, Placement::Dominating, NodeOrigin::Authored, false)]
#[case(None, Placement::HarnessLocal, NodeOrigin::Authored, false)]
#[case(
    Some(DeadCodeCoverage::DeadCode),
    Placement::HarnessLocal,
    NodeOrigin::Authored,
    false
)]
#[case(
    Some(DeadCodeCoverage::DeadCode),
    Placement::InSupport,
    NodeOrigin::Generated,
    false
)]
#[case(
    Some(DeadCodeCoverage::DeadCode),
    Placement::Dominating,
    NodeOrigin::Generated,
    false
)]
#[case(
    Some(DeadCodeCoverage::DeadCode),
    Placement::InSupport,
    NodeOrigin::Authored,
    true
)]
#[case(
    Some(DeadCodeCoverage::DeadCode),
    Placement::Dominating,
    NodeOrigin::Authored,
    true
)]
#[case(
    Some(DeadCodeCoverage::UnusedGroup),
    Placement::InSupport,
    NodeOrigin::Authored,
    true
)]
#[case(
    Some(DeadCodeCoverage::UnusedGroup),
    Placement::Dominating,
    NodeOrigin::Authored,
    true
)]
#[case(
    Some(DeadCodeCoverage::UnusedGroup),
    Placement::HarnessLocal,
    NodeOrigin::Authored,
    false
)]
#[case(
    Some(DeadCodeCoverage::RenamedAlias),
    Placement::InSupport,
    NodeOrigin::Authored,
    true
)]
fn report_decision_table(
    #[case] coverage: Option<DeadCodeCoverage>,
    #[case] placement: Placement,
    #[case] origin: NodeOrigin,
    #[case] expected: bool,
) {
    let suppression = coverage.map(|class| {
        let attribute =
            LintLevelAttribute::new(LintLevel::Allow, [coverage_lint_name(class).to_owned()]);
        dead_code_suppression(&attribute).expect("a coverage name should suppress")
    });
    assert_eq!(
        should_report(suppression, placement, origin).is_some(),
        expected,
        "coverage={coverage:?}, placement={placement:?}, origin={origin:?}"
    );
}

/// The attribute spelling for each coverage class.
const fn coverage_lint_name(coverage: DeadCodeCoverage) -> &'static str {
    match coverage {
        DeadCodeCoverage::DeadCode => "dead_code",
        DeadCodeCoverage::RenamedAlias => "unused_tuple_struct_fields",
        DeadCodeCoverage::UnusedGroup => "unused",
    }
}
