//! Unit tests for compile-report classification.

use super::{tests::accepted, *};

#[test]
fn an_accepted_report_is_accepted() {
    assert_eq!(
        classify(CONTROL_PACKAGE, &accepted()),
        CompileOutcome::Accepted {
            warning_codes: vec![]
        },
        "a successful build with an artefact must be accepted"
    );
}

#[test]
fn a_successful_finish_is_enough_under_cargo_check() {
    // `cargo check` emits no `compiler-artifact`; the finish message plus a
    // zero exit status is the whole witness that the crate type-checked.
    let report = CompileReport {
        messages: vec![CargoMessage::BuildFinished { success: true }],
        exit_code: Some(0),
        failure: None,
    };
    assert!(
        matches!(
            classify(CONTROL_PACKAGE, &report),
            CompileOutcome::Accepted { .. }
        ),
        "a successful finish must be accepted under cargo check"
    );
}

#[test]
fn a_zero_exit_without_a_successful_finish_is_inconclusive() {
    let report = CompileReport {
        messages: vec![CargoMessage::BuildFinished { success: false }],
        exit_code: Some(0),
        failure: None,
    };
    assert!(
        matches!(
            classify(CONTROL_PACKAGE, &report),
            CompileOutcome::Inconclusive { .. }
        ),
        "a run with no successful finish must be inconclusive"
    );
}

#[test]
fn a_report_without_an_exit_code_is_inconclusive() {
    let report = CompileReport {
        messages: vec![CargoMessage::Diagnostic {
            code: Some(String::from("E0499")),
            level: String::from("error"),
        }],
        exit_code: None,
        failure: None,
    };
    let outcome = classify(CANARY_PACKAGE, &report);
    assert!(
        matches!(outcome, CompileOutcome::Inconclusive { .. }),
        "a run that never started must not be a rejection, got {outcome:?}"
    );
    assert!(
        !outcome.codes().contains(&String::from("E0499")),
        "an inconclusive run must report no codes"
    );
}

#[test]
fn a_failing_run_without_a_code_is_inconclusive() {
    // A leaked `-D warnings` fails the build with lint codes, not with a
    // borrow-checker error. Reporting that as a rejection would let a
    // broken environment masquerade as a compiler verdict.
    let report = CompileReport {
        messages: vec![
            CargoMessage::Diagnostic {
                code: Some(String::from("dead_code")),
                level: String::from("error"),
            },
            CargoMessage::BuildFinished { success: false },
        ],
        exit_code: Some(101),
        failure: None,
    };
    let outcome = classify(CANARY_PACKAGE, &report);
    assert!(
        matches!(outcome, CompileOutcome::Rejected { .. }),
        "a lint-coded failure is still a rejection, got {outcome:?}"
    );
    let no_code = CompileReport {
        messages: vec![CargoMessage::BuildFinished { success: false }],
        exit_code: Some(101),
        failure: None,
    };
    assert!(
        matches!(
            classify(CANARY_PACKAGE, &no_code),
            CompileOutcome::Inconclusive { .. }
        ),
        "a failure with no code must be inconclusive"
    );
}

#[test]
fn warning_codes_are_sorted_and_deduplicated() {
    let report = CompileReport {
        messages: vec![
            CargoMessage::Diagnostic {
                code: Some(String::from("unused_variables")),
                level: String::from("warning"),
            },
            CargoMessage::Diagnostic {
                code: Some(String::from("dead_code")),
                level: String::from("warning"),
            },
            CargoMessage::Diagnostic {
                code: Some(String::from("dead_code")),
                level: String::from("warning"),
            },
            CargoMessage::Artefact {
                package: String::from(CONTROL_PACKAGE),
            },
            CargoMessage::BuildFinished { success: true },
        ],
        exit_code: Some(0),
        failure: None,
    };
    assert_eq!(
        classify(CONTROL_PACKAGE, &report),
        CompileOutcome::Accepted {
            warning_codes: vec![String::from("dead_code"), String::from("unused_variables")]
        },
        "warning codes must be sorted and free of duplicates"
    );
}
