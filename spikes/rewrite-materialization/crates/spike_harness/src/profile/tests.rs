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

    fn compile_sources(
        &mut self,
        package: &str,
        _sources: &spike_contract::SourceMap,
        flags: &[String],
    ) -> Result<CompileReport, HarnessError> {
        self.compile(package, flags)
    }

    fn check_formatting(
        &mut self,
        package: &str,
        _sources: &spike_contract::SourceMap,
    ) -> Result<FormatReport, HarnessError> {
        Err(HarnessError::Compiler {
            message: format!("no canned formatting answer for {package}"),
        })
    }

    fn compiler_commit(&mut self) -> Result<Option<String>, HarnessError> {
        Ok(Some(String::from(
            "57d06900fd7d9ee06d3a7f323bb77f17ab3cfaf8",
        )))
    }
}

/// Build a compile report from its messages and exit status.
pub(super) fn report(exit_code: i32, messages: Vec<CargoMessage>) -> CompileReport {
    CompileReport {
        messages,
        exit_code: Some(exit_code),
    }
}

pub(super) fn accepted(package: &str) -> CompileReport {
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

pub(super) fn rejected(_package: &str, code: &str) -> CompileReport {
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

#[test]
fn a_toolchain_mismatch_makes_both_profiles_unavailable() {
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
    let probe = probe_with_expected(
        &mut executor,
        &[(String::from("own001"), String::from("deadbeef0"))],
    )
    .expect("the toolchain probe must run");
    assert!(
        matches!(probe.result, ProbeResult::Unavailable { .. }),
        "a commit mismatch must make the profiles unavailable, got {probe:?}"
    );
    assert!(
        probe.result.profile(ProfileName::Nll).is_none()
            && probe.result.profile(ProfileName::PoloniusNext).is_none(),
        "both profiles must be unavailable on a mismatch"
    );
}

#[test]
fn a_matching_toolchain_still_probes_both_profiles() {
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
    let probe = probe_with_expected(
        &mut executor,
        &[(String::from("own001"), String::from("57d06900f"))],
    )
    .expect("the toolchain probe must run");
    assert!(
        matches!(probe.result, ProbeResult::Available { .. }),
        "a matching commit must let both profiles be selected, got {probe:?}"
    );
}
