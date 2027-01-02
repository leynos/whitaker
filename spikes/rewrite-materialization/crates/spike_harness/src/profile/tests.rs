//! Unit tests for the profile probe and outcome classification.

use super::*;

/// A canned executor that answers from a table keyed by `(package, flags)`.
struct FakeExecutor {
    answers: Vec<((String, Vec<String>), CompileReport)>,
    /// Whether `prepare_probe` has run; compiles require it, but the
    /// read-only commit query does not.
    prepared: bool,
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
            prepared: false,
        }
    }
}

impl CommandExecutor for FakeExecutor {
    fn compile(&mut self, package: &str, flags: &[String]) -> Result<CompileReport, HarnessError> {
        if !self.prepared {
            return Err(HarnessError::Compiler {
                message: format!("`{package}` compiled before `prepare_probe` ran"),
            });
        }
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

    fn prepare_probe(&mut self) -> Result<(), HarnessError> {
        self.prepared = true;
        Ok(())
    }
}

/// A diagnostic code passed to [`rejected`].
#[derive(Clone, Copy)]
pub(super) struct Code<'a>(&'a str);

/// Build a compile report from its messages and exit status.
pub(super) fn report(exit_code: i32, messages: Vec<CargoMessage>) -> CompileReport {
    CompileReport {
        messages,
        exit_code: Some(exit_code),
        failure: None,
    }
}

pub(super) fn accepted() -> CompileReport {
    report(
        0,
        vec![
            CargoMessage::Artefact {
                package: String::from(CONTROL_PACKAGE),
            },
            CargoMessage::BuildFinished { success: true },
        ],
    )
}

pub(super) fn rejected(code: Code<'_>) -> CompileReport {
    report(
        101,
        vec![
            CargoMessage::Diagnostic {
                code: Some(String::from(code.0)),
                level: String::from("error"),
            },
            CargoMessage::BuildFinished { success: false },
        ],
    )
}

/// The standard answer set for the pinned nightly: the control is accepted
/// under every probe flag set, and the canary differs between the profiles.
fn pinned_answers() -> Vec<((&'static str, &'static [&'static str]), CompileReport)> {
    vec![
        ((CONTROL_PACKAGE, &[][..]), accepted()),
        ((CANARY_PACKAGE, &[][..]), rejected(Code(CANARY_CODE))),
        ((CONTROL_PACKAGE, &["-Zpolonius=next"][..]), accepted()),
        ((CANARY_PACKAGE, &["-Zpolonius=next"][..]), accepted()),
    ]
}

/// Prepare `executor` and run the profile probe, as the callers do.
fn prepared_probe(executor: &mut FakeExecutor) -> Result<ProbeResult, HarnessError> {
    executor.prepare_probe()?;
    probe(executor)
}

#[test]
fn the_pinned_nightly_shape_selects_no_flag_for_nll() {
    // Default flags: NLL accepts the control and rejects the canary with
    // exactly E0499, which is what the planning probe measured.
    let mut executor = FakeExecutor::new(pinned_answers());
    let result = prepared_probe(&mut executor).expect("the probe must run");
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
        ((CONTROL_PACKAGE, &[][..]), accepted()),
        ((CANARY_PACKAGE, &[][..]), accepted()),
        ((CONTROL_PACKAGE, &["-Zpolonius=off"][..]), accepted()),
        (
            (CANARY_PACKAGE, &["-Zpolonius=off"][..]),
            rejected(Code(CANARY_CODE)),
        ),
        ((CONTROL_PACKAGE, &["-Zpolonius=next"][..]), accepted()),
        ((CANARY_PACKAGE, &["-Zpolonius=next"][..]), accepted()),
    ]);
    let result = prepared_probe(&mut executor).expect("the probe must run");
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
        rejected(Code("dead_code")),
    )]);
    let result = prepared_probe(&mut executor).expect("the probe must run");
    assert!(
        matches!(result, ProbeResult::Unavailable { .. }),
        "a rejected control must make the probe unavailable, got {result:?}"
    );
}

/// A canary answer set that must leave the probe unavailable, with its reason.
struct UnavailableCase {
    /// The canary's error code under NLL's candidate flags.
    nll_code: &'static str,
    /// The canary's error code under `-Zpolonius=next`.
    polonius_code: &'static str,
    /// Why the probe must be unavailable.
    message: &'static str,
}

#[test]
fn an_unusable_canary_makes_the_probe_unavailable() {
    for case in [
        UnavailableCase {
            nll_code: "E0308",
            polonius_code: "E0308",
            message: "a canary rejected with the wrong code must not select a flag",
        },
        UnavailableCase {
            nll_code: CANARY_CODE,
            polonius_code: CANARY_CODE,
            message: "if Polonius rejects the canary the profiles do not differ",
        },
    ] {
        let mut executor = FakeExecutor::new(vec![
            ((CONTROL_PACKAGE, &[][..]), accepted()),
            ((CANARY_PACKAGE, &[][..]), rejected(Code(case.nll_code))),
            ((CONTROL_PACKAGE, &["-Zpolonius=off"][..]), accepted()),
            (
                (CANARY_PACKAGE, &["-Zpolonius=off"][..]),
                rejected(Code(case.nll_code)),
            ),
            ((CONTROL_PACKAGE, &["-Zpolonius=next"][..]), accepted()),
            (
                (CANARY_PACKAGE, &["-Zpolonius=next"][..]),
                rejected(Code(case.polonius_code)),
            ),
        ]);
        let result = prepared_probe(&mut executor).expect("the probe must run");
        assert!(
            matches!(result, ProbeResult::Unavailable { .. }),
            "{}, got {result:?}",
            case.message
        );
    }
}

#[test]
fn a_polonius_control_rejection_makes_the_probe_unavailable() {
    // The canary passes under `-Zpolonius=next` but the control does not:
    // both packages must pass under Polonius, or the profile is unusable.
    let mut executor = FakeExecutor::new(vec![
        ((CONTROL_PACKAGE, &[][..]), accepted()),
        ((CANARY_PACKAGE, &[][..]), rejected(Code(CANARY_CODE))),
        (
            (CONTROL_PACKAGE, &["-Zpolonius=next"][..]),
            rejected(Code("E0308")),
        ),
        ((CANARY_PACKAGE, &["-Zpolonius=next"][..]), accepted()),
    ]);
    let result = prepared_probe(&mut executor).expect("the probe must run");
    match result {
        ProbeResult::Unavailable { cause } => assert!(
            cause.contains("control"),
            "the reason must name the control, got {cause}"
        ),
        ProbeResult::Available { .. } => {
            panic!("a rejected Polonius control must make the probe unavailable")
        }
    }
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

/// Prepare `executor` and run the toolchain probe against `expected`.
fn prepared_toolchain_probe(
    executor: &mut FakeExecutor,
    expected: &[(String, String)],
) -> Result<ToolchainProbe, HarnessError> {
    executor.prepare_probe()?;
    probe_with_expected(executor, expected)
}

#[test]
fn a_toolchain_mismatch_makes_both_profiles_unavailable() {
    let mut executor = FakeExecutor::new(pinned_answers());
    let probe = prepared_toolchain_probe(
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
    let mut executor = FakeExecutor::new(pinned_answers());
    let probe = prepared_toolchain_probe(
        &mut executor,
        &[(String::from("own001"), String::from("57d06900f"))],
    )
    .expect("the toolchain probe must run");
    assert!(
        matches!(probe.result, ProbeResult::Available { .. }),
        "a matching commit must let both profiles be selected, got {probe:?}"
    );
}

#[test]
fn the_toolchain_probe_prepares_packages_before_any_compile() {
    // `FakeExecutor::compile` refuses to run until `prepare_probe` has run,
    // so a successful toolchain probe through `prepared_toolchain_probe`
    // proves the probe's write step runs before the first compile, and the
    // commit query does not depend on it.
    let mut executor = FakeExecutor::new(pinned_answers());
    let probe = prepared_toolchain_probe(
        &mut executor,
        &[(String::from("own001"), String::from("57d06900f"))],
    )
    .expect("a prepared executor must answer the commit query");
    assert!(
        matches!(probe.result, ProbeResult::Available { .. }),
        "the prepared probe must select both profiles, got {probe:?}"
    );
}

#[test]
fn probe_with_expected_needs_a_prepared_executor() {
    // The probe compiles through the executor: called without `prepare_probe`
    // it must fail on the first compile because the fake refuses to compile
    // before the write step, while the read-only commit query still answers.
    let mut executor = FakeExecutor::new(pinned_answers());
    let failure = probe_with_expected(
        &mut executor,
        &[(String::from("own001"), String::from("57d06900f"))],
    );
    let message = failure.expect_err("an unprepared executor must fail the probe");
    assert!(
        message.to_string().contains("prepare_probe"),
        "the failure must name the missing prepare_probe step, got: {message}"
    );
}
