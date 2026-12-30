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
        let cause = match &toolchain.result {
            ProbeResult::Unavailable { cause } => cause.clone(),
            ProbeResult::Available { .. } => String::from("the probe is unavailable"),
        };
        return Ok((
            Vec::new(),
            vec![GateOutcome::inconclusive(
                "compiler",
                format!("the capability probe is unavailable: {cause}"),
            )],
        ));
    };
    let fixture = &loaded.fixture.manifest.fixture;
    let selected = requested_profiles(compiles);
    let baseline = compile_selected(
        executor,
        &CompileRequest {
            package: &format!("{fixture}-before"),
            side: "before",
            sources: &loaded.before,
            flags: &flags,
        },
        &selected,
    )?;
    let candidate = compile_selected(
        executor,
        &CompileRequest {
            package: &format!("{fixture}-candidate"),
            side: "after",
            sources: applied,
            flags: &flags,
        },
        &selected,
    )?;
    let mut recorded = baseline.clone();
    recorded.extend(candidate.iter().cloned());
    let mut gates = Vec::new();
    if let Some(outcome) = recorded.iter().find(|outcome| !is_evidence(outcome)) {
        gates.push(GateOutcome::inconclusive(
            "compiler",
            format!(
                "{} {} compile outcome was inconclusive",
                outcome.side, outcome.profile
            ),
        ));
    } else if let Some(detail) = first_expectation_failure(compiles, &recorded) {
        gates.push(GateOutcome::failed("compiler", detail));
    } else {
        gates.push(GateOutcome::passed(
            "compiler",
            format!(
                "baseline and rewritten outcomes matched the manifest for {} profile(s)",
                selected.len()
            ),
        ));
    }
    if let Some(detail) = first_new_warning(&baseline, &candidate) {
        gates.push(GateOutcome::failed("warnings", detail));
    } else {
        gates.push(GateOutcome::passed(
            "warnings",
            String::from("no new warning codes"),
        ));
    }
    Ok((recorded, gates))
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
