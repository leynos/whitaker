//! Step 10: compile the baseline and rewritten candidate under each profile.

use spike_contract::SourceMap;

use crate::{
    compiler::{
        CompileRequest,
        ProfileFlags,
        compile_selected,
        first_expectation_failure,
        first_new_warning,
        from_recorded,
    },
    fixture::{loader::LoadedFixtureTree, manifest::Expectation},
    profile::{CommandExecutor, ProbeResult, ProfileName, ToolchainProbe},
    report::{GateOutcome, ProfileOutcome},
    spike_error::HarnessError,
};

/// Step 10: compile baseline and candidate under the requested profiles.
///
/// Returns the recorded profile outcomes and the gates that failed or passed.
/// A probe that is unavailable makes the fixture inconclusive; an expectation
/// mismatch or a new warning fails it.
pub(super) fn gate_compiler<E: CommandExecutor>(
    executor: &mut E,
    loaded: &LoadedFixtureTree,
    toolchain: &ToolchainProbe,
    applied: &SourceMap,
) -> Result<(Vec<ProfileOutcome>, Vec<GateOutcome>), HarnessError> {
    let Expectation::Success { compiles, .. } = &loaded.fixture.manifest.expect else {
        return Ok((Vec::new(), Vec::new()));
    };
    let Some(flags) = ProfileFlags::from_probe(&toolchain.result) else {
        return Ok((Vec::new(), vec![unavailable_gate(&toolchain.result)]));
    };
    let fixture = &loaded.fixture.manifest.fixture;
    let selected = requested_profiles(compiles);
    let baseline_package = format!("{fixture}-before");
    let baseline = compile_selected(
        executor,
        &CompileRequest {
            package: &baseline_package,
            side: "before",
            sources: &loaded.before,
            flags: &flags,
        },
        &selected,
    )?;
    let candidate_package = format!("{fixture}-candidate");
    let candidate = compile_selected(
        executor,
        &CompileRequest {
            package: &candidate_package,
            side: "after",
            sources: applied,
            flags: &flags,
        },
        &selected,
    )?;
    let mut recorded = baseline.clone();
    recorded.extend(candidate.iter().cloned());
    let gates = vec![
        compiler_verdict(compiles, &recorded, selected.len()),
        warning_verdict(&baseline, &candidate),
    ];
    Ok((recorded, gates))
}

/// Record the inconclusive compiler gate for an unavailable probe.
fn unavailable_gate(result: &ProbeResult) -> GateOutcome {
    let cause = match result {
        ProbeResult::Unavailable { cause } => cause.clone(),
        ProbeResult::Available { .. } => String::from("the probe is unavailable"),
    };
    GateOutcome::inconclusive(
        "compiler",
        format!("the capability probe is unavailable: {cause}"),
    )
}

/// Return the compiler gate's verdict for the recorded outcomes.
fn compiler_verdict(
    compiles: &[crate::fixture::manifest::CompileExpectation],
    recorded: &[ProfileOutcome],
    selected: usize,
) -> GateOutcome {
    if let Some(outcome) = recorded.iter().find(|outcome| !is_evidence(outcome)) {
        return GateOutcome::inconclusive(
            "compiler",
            format!(
                "{} {} compile outcome was inconclusive",
                outcome.side, outcome.profile
            ),
        );
    }
    if let Some(detail) = first_expectation_failure(compiles, recorded) {
        return GateOutcome::failed("compiler", detail);
    }
    GateOutcome::passed(
        "compiler",
        format!("baseline and rewritten outcomes matched the manifest for {selected} profile(s)"),
    )
}

/// Return the warnings gate's verdict for baseline and candidate outcomes.
fn warning_verdict(baseline: &[ProfileOutcome], candidate: &[ProfileOutcome]) -> GateOutcome {
    if let Some(detail) = first_new_warning(baseline, candidate) {
        return GateOutcome::failed("warnings", detail);
    }
    GateOutcome::passed("warnings", String::from("no new warning codes"))
}

/// Return the profiles a manifest requests, in fixed order.
fn requested_profiles(
    compiles: &[crate::fixture::manifest::CompileExpectation],
) -> Vec<ProfileName> {
    crate::compiler::profile_order()
        .into_iter()
        .filter(|name| {
            compiles
                .iter()
                .any(|expectation| expectation.profile == name.as_str())
        })
        .collect()
}

/// Return whether a recorded outcome is compiler evidence.
fn is_evidence(outcome: &ProfileOutcome) -> bool {
    !matches!(
        from_recorded(outcome),
        crate::profile::CompileOutcome::Inconclusive { .. }
    )
}
