//! Unit tests for the profile probe and outcome classification.

use super::*;

/// A canned executor that answers from a table keyed by `(package, flags)`.
struct FakeExecutor {
    answers: Vec<((String, Vec<String>), CompileReport)>,
}

impl FakeExecutor {
    fn new(answers: Vec<((&str, &[&str]), CompileReport)>) -> Self {
        Self {
            answers: answers
                .into_iter()
                .map(|((package, flags), report)| {
                    (
                        (
                            String::from(package),
                            flags.iter().map(|flag| String::from(*flag)).collect(),
                        ),
                        report,
                    )
                })
                .collect(),
        }
    }
}

impl CommandExecutor for FakeExecutor {
    fn compile(&mut self, package: &str, flags: &[String]) -> Result<CompileReport, HarnessError> {
        self.answers
            .iter()
            .find(|((name, wanted), _)| name == package && wanted == flags)
            .map(|(_, report)| report.clone())
            .ok_or_else(|| HarnessError::Compiler {
                message: format!("no canned answer for {package} with {flags:?}"),
            })
    }
}

/// Build a compile report from its messages and exit status.
fn report(exit_code: i32, messages: Vec<CargoMessage>) -> CompileReport {
    CompileReport {
        messages,
        exit_code: Some(exit_code),
    }
}

fn accepted(package: &str) -> CompileReport {
    report(
        0,
        vec![
            CargoMessage::Artefact {
                package: String::from(package),
            },
            CargoMessage::BuildFinished { success: true },
        ],
    )
}

fn rejected(_package: &str, code: &str) -> CompileReport {
    report(
        101,
        vec![
            CargoMessage::Diagnostic {
                code: Some(String::from(code)),
                level: String::from("error"),
            },
            CargoMessage::BuildFinished { success: false },
        ],
    )
}

#[test]
fn an_accepted_report_is_accepted() {
    assert_eq!(
        classify(CONTROL_PACKAGE, &accepted(CONTROL_PACKAGE)),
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
    };
    let outcome = classify(CANARY_PACKAGE, &report);
    assert!(
        matches!(outcome, CompileOutcome::Rejected { .. }),
        "a lint-coded failure is still a rejection, got {outcome:?}"
    );
    let no_code = CompileReport {
        messages: vec![CargoMessage::BuildFinished { success: false }],
        exit_code: Some(101),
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
    };
    assert_eq!(
        classify(CONTROL_PACKAGE, &report),
        CompileOutcome::Accepted {
            warning_codes: vec![String::from("dead_code"), String::from("unused_variables")]
        },
        "warning codes must be sorted and free of duplicates"
    );
}

#[test]
fn the_pinned_nightly_shape_selects_no_flag_for_nll() {
    // Default flags: NLL accepts the control and rejects the canary with
    // exactly E0499, which is what the planning probe measured.
    let mut executor = FakeExecutor::new(vec![
        ((CONTROL_PACKAGE, &[][..]), accepted(CONTROL_PACKAGE)),
        (
            (CANARY_PACKAGE, &[][..]),
            rejected(CANARY_PACKAGE, CANARY_CODE),
        ),
        (
            (CANARY_PACKAGE, &["-Zpolonius=next"][..]),
            accepted(CANARY_PACKAGE),
        ),
    ]);
    let result = probe(&mut executor).expect("the probe must run");
    match result {
        ProbeResult::Available { nll, polonius } => {
            assert!(
                nll.flags.is_empty(),
                "the pinned nightly selects no flag for NLL, got {nll:?}"
            );
            assert_eq!(
                polonius.flags,
                ["-Zpolonius=next"],
                "Polonius must be selected explicitly"
            );
        }
        ProbeResult::Unavailable { cause } => panic!("the probe must succeed, got {cause}"),
    }
}

#[test]
fn a_newer_nightly_shape_selects_polonius_off_for_nll() {
    // The default is Polonius: the canary is accepted with no flags, so
    // `-Zpolonius=off` must be tried and must qualify.
    let mut executor = FakeExecutor::new(vec![
        ((CONTROL_PACKAGE, &[][..]), accepted(CONTROL_PACKAGE)),
        ((CANARY_PACKAGE, &[][..]), accepted(CANARY_PACKAGE)),
        (
            (CONTROL_PACKAGE, &["-Zpolonius=off"][..]),
            accepted(CONTROL_PACKAGE),
        ),
        (
            (CANARY_PACKAGE, &["-Zpolonius=off"][..]),
            rejected(CANARY_PACKAGE, CANARY_CODE),
        ),
        (
            (CANARY_PACKAGE, &["-Zpolonius=next"][..]),
            accepted(CANARY_PACKAGE),
        ),
    ]);
    let result = probe(&mut executor).expect("the probe must run");
    match result {
        ProbeResult::Available { nll, .. } => assert_eq!(
            nll.flags,
            ["-Zpolonius=off"],
            "a Polonius-default nightly must select -Zpolonius=off for NLL"
        ),
        ProbeResult::Unavailable { cause } => panic!("the probe must succeed, got {cause}"),
    }
}

#[test]
fn a_control_rejected_by_default_makes_the_probe_unavailable() {
    // A leaked `-D warnings` fails the control, which must stop the probe
    // rather than let the canary pick a flag on bad evidence.
    let mut executor = FakeExecutor::new(vec![(
        (CONTROL_PACKAGE, &[][..]),
        rejected(CONTROL_PACKAGE, "dead_code"),
    )]);
    let result = probe(&mut executor).expect("the probe must run");
    assert!(
        matches!(result, ProbeResult::Unavailable { .. }),
        "a rejected control must make the probe unavailable, got {result:?}"
    );
}

#[test]
fn a_canary_rejected_for_another_reason_makes_the_probe_unavailable() {
    let mut executor = FakeExecutor::new(vec![
        ((CONTROL_PACKAGE, &[][..]), accepted(CONTROL_PACKAGE)),
        ((CANARY_PACKAGE, &[][..]), rejected(CANARY_PACKAGE, "E0308")),
        (
            (CONTROL_PACKAGE, &["-Zpolonius=off"][..]),
            accepted(CONTROL_PACKAGE),
        ),
        (
            (CANARY_PACKAGE, &["-Zpolonius=off"][..]),
            rejected(CANARY_PACKAGE, "E0308"),
        ),
    ]);
    let result = probe(&mut executor).expect("the probe must run");
    assert!(
        matches!(result, ProbeResult::Unavailable { .. }),
        "a canary rejected with the wrong code must not select a flag, got {result:?}"
    );
}

#[test]
fn polonius_rejecting_the_canary_makes_the_probe_unavailable() {
    let mut executor = FakeExecutor::new(vec![
        ((CONTROL_PACKAGE, &[][..]), accepted(CONTROL_PACKAGE)),
        (
            (CANARY_PACKAGE, &[][..]),
            rejected(CANARY_PACKAGE, CANARY_CODE),
        ),
        (
            (CANARY_PACKAGE, &["-Zpolonius=next"][..]),
            rejected(CANARY_PACKAGE, CANARY_CODE),
        ),
    ]);
    let result = probe(&mut executor).expect("the probe must run");
    assert!(
        matches!(result, ProbeResult::Unavailable { .. }),
        "if Polonius rejects the canary the profiles do not differ, got {result:?}"
    );
}

#[test]
fn a_profile_resolves_by_name_when_available() {
    let result = ProbeResult::Available {
        nll: SelectedProfile {
            name: ProfileName::Nll,
            flags: vec![],
        },
        polonius: SelectedProfile {
            name: ProfileName::PoloniusNext,
            flags: vec![String::from("-Zpolonius=next")],
        },
    };
    assert!(
        result.profile(ProfileName::Nll).is_some(),
        "NLL must resolve"
    );
    assert!(
        result.profile(ProfileName::PoloniusNext).is_some(),
        "Polonius must resolve"
    );
    let unavailable = ProbeResult::Unavailable {
        cause: String::from("no toolchain"),
    };
    assert!(
        unavailable.profile(ProfileName::Nll).is_none(),
        "an unavailable probe must resolve no profile"
    );
}

#[test]
fn the_profile_names_round_trip() {
    for name in [ProfileName::Nll, ProfileName::PoloniusNext] {
        assert_eq!(
            ProfileName::parse(name.as_str()),
            Some(name),
            "{name:?} must round-trip through its wire name"
        );
    }
    assert_eq!(
        ProfileName::parse("legacy"),
        None,
        "an unknown name must not resolve"
    );
}

#[test]
fn the_capability_probe_always_tries_no_flag_first() {
    // The order is part of the evidence: it records that this nightly's
    // default really is NLL rather than that a flag was simply accepted.
    assert!(
        nll_flag_candidates().first().is_some_and(Vec::is_empty),
        "the first candidate must be no flag at all"
    );
}
