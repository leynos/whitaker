//! Unit tests for the compiler outcome matching helpers.

use crate::{
    compiler::{is_compiler_evidence, matches_expectation},
    fixture::manifest::ExpectedCompile,
    profile::CompileOutcome,
};

#[test]
fn an_accepted_outcome_matches_an_accepted_expectation() {
    assert!(
        matches_expectation(
            &CompileOutcome::Accepted {
                warning_codes: vec![]
            },
            ExpectedCompile::Accepted,
            &[]
        ),
        "acceptance must match acceptance"
    );
}

#[test]
fn a_rejection_must_carry_exactly_the_expected_codes() {
    let rejected = CompileOutcome::Rejected {
        codes: vec![String::from("E0499")],
        warning_codes: vec![],
    };
    assert!(
        matches_expectation(
            &rejected,
            ExpectedCompile::Rejected,
            &[String::from("E0499")]
        ),
        "the exact code set must match"
    );
    assert!(
        !matches_expectation(
            &rejected,
            ExpectedCompile::Rejected,
            &[String::from("E0499"), String::from("E0502")]
        ),
        "a subset must not match an exact expectation"
    );
}

#[test]
fn an_inconclusive_outcome_never_satisfies_an_acceptance() {
    let inconclusive = CompileOutcome::Inconclusive {
        cause: String::from("deadline"),
    };
    assert!(
        !matches_expectation(&inconclusive, ExpectedCompile::Accepted, &[]),
        "an inconclusive run must not pass an acceptance expectation"
    );
    assert!(
        !is_compiler_evidence(&inconclusive),
        "an inconclusive run is not compiler evidence"
    );
}
