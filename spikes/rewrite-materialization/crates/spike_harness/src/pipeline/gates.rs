//! Gate evaluation and profile reporting for the validation pipeline.
//!
//! Each gate is a small function returning a [`GateOutcome`]; this module
//! owns the decision logic, while the parent orchestrates fixture loading and
//! the determinism runs.

use std::collections::BTreeMap;

use spike_contract::{
    ByteRange,
    MaterializeOutcome,
    MaterializeOutcomeWire,
    SourceMap,
    TextEditPlan,
    WorkspaceRelativePath,
};
use spike_plan::{
    apply_canonical_plan,
    canonicalize_plan,
    edit_range_set,
    untouched_bytes_preserved,
};

use crate::{
    determinism::Determinism,
    fixture::{loader::LoadedFixtureTree, manifest::Expectation},
    report::{GateOutcome, ProfileOutcome},
};

/// Return the canonical ranges a manifest declares.
fn declared_range_set(
    loaded: &LoadedFixtureTree,
) -> Option<BTreeMap<WorkspaceRelativePath, Vec<ByteRange>>> {
    let Expectation::Success { edits, .. } = &loaded.fixture.manifest.expect else {
        return None;
    };
    let mut ranges: BTreeMap<WorkspaceRelativePath, Vec<ByteRange>> = BTreeMap::new();
    for edit in edits {
        let path = WorkspaceRelativePath::new(&edit.path).ok()?;
        ranges
            .entry(path)
            .or_default()
            .push(ByteRange::new(edit.range[0], edit.range[1]));
    }
    for declared in ranges.values_mut() {
        declared.sort();
    }
    Some(ranges)
}

/// Parse a backend's outcome bytes.
fn read_outcome(bytes: &[u8]) -> Result<MaterializeOutcome, String> {
    let wire: MaterializeOutcomeWire =
        serde_json::from_slice(bytes).map_err(|error| format!("unreadable outcome: {error}"))?;
    wire.into_outcome()
        .map_err(|fault| format!("unreadable outcome: {fault}"))
}

/// Evaluate every gate for one fixture.
pub(super) fn evaluate(
    loaded: &LoadedFixtureTree,
    determinism: &Determinism,
    runs: usize,
) -> Vec<GateOutcome> {
    let mut gates = vec![gate_determinism(determinism, runs)];
    match &loaded.fixture.manifest.expect {
        Expectation::BackendRejection { diagnostic_key, .. } => {
            gates.push(gate_rejection(determinism, diagnostic_key));
        }
        Expectation::Success { .. } => {
            gates.extend(gate_success(loaded, determinism));
        }
    }
    gates
}

/// Step 5: determinism.
fn gate_determinism(determinism: &Determinism, runs: usize) -> GateOutcome {
    match determinism {
        Determinism::Agreed { runs: agreed, .. } => {
            GateOutcome::passed("determinism", format!("{agreed} runs agreed")).with_note(
                if determinism.is_evidential(runs) {
                    String::new()
                } else {
                    format!("not evidential: {runs} runs, 100 required")
                },
            )
        }
        Determinism::Diverged {
            first_run,
            diverging_run,
            ..
        } => GateOutcome::failed(
            "determinism",
            format!("run {diverging_run} differed from run {first_run}"),
        ),
        Determinism::Inconclusive { run, error } => GateOutcome::inconclusive(
            "determinism",
            format!("run {run}: {}", error.diagnostic_key()),
        ),
    }
}

/// Step 3: assert the rejection a fixture expects.
fn gate_rejection(determinism: &Determinism, expected_key: &str) -> GateOutcome {
    let Some(bytes) = determinism.reference_bytes() else {
        return GateOutcome::inconclusive(
            "rejection",
            String::from("no agreed outcome to compare"),
        );
    };
    match read_outcome(bytes) {
        Err(message) => GateOutcome::failed("rejection", message),
        Ok(MaterializeOutcome::Planned { .. }) => GateOutcome::failed(
            "rejection",
            String::from("a plan was produced where a rejection was expected"),
        ),
        Ok(MaterializeOutcome::Rejected { diagnostic, .. }) => {
            if diagnostic.key == expected_key {
                GateOutcome::passed("rejection", format!("rejected with `{expected_key}`"))
            } else {
                GateOutcome::failed(
                    "rejection",
                    format!(
                        "rejected with `{}`, expected `{expected_key}`",
                        diagnostic.key
                    ),
                )
            }
        }
    }
}

/// Steps 4, 6, 7, and 8 for a success fixture.
fn gate_success(loaded: &LoadedFixtureTree, determinism: &Determinism) -> Vec<GateOutcome> {
    let Some(bytes) = determinism.reference_bytes() else {
        return vec![GateOutcome::inconclusive(
            "plan",
            String::from("no agreed outcome to read"),
        )];
    };
    let plan = match read_outcome(bytes) {
        Ok(MaterializeOutcome::Planned { raw_plan, .. }) => raw_plan,
        Ok(MaterializeOutcome::Rejected { diagnostic, .. }) => {
            return vec![GateOutcome::failed(
                "plan",
                format!("the backend rejected the intent with `{}`", diagnostic.key),
            )];
        }
        Err(message) => return vec![GateOutcome::failed("plan", message)],
    };
    canonical_and_apply(loaded, &plan)
}

/// Steps 4, 6, 7, and 8 over one raw plan.
fn canonical_and_apply(loaded: &LoadedFixtureTree, plan: &TextEditPlan) -> Vec<GateOutcome> {
    let declared = loaded.fixture.intent.declared_paths();
    let canonical = match canonicalize_plan(plan, &declared, &loaded.before) {
        Ok(canonical) => canonical,
        Err(violation) => {
            return vec![GateOutcome::failed(
                "plan",
                format!("{} (`{}`)", violation, violation.diagnostic_key()),
            )];
        }
    };
    vec![
        GateOutcome::passed(
            "plan",
            format!("{} edits canonicalized", canonical.edit_count()),
        ),
        gate_expected_ranges(loaded, &canonical),
        gate_rewritten(loaded, &canonical),
    ]
}

/// The exact expected range-set comparison, before any application.
fn gate_expected_ranges(
    loaded: &LoadedFixtureTree,
    canonical: &spike_plan::CanonicalPlan,
) -> GateOutcome {
    let Some(expected) = declared_range_set(loaded) else {
        return GateOutcome::inconclusive(
            "expected-ranges",
            String::from("the manifest declares no ranges"),
        );
    };
    let actual = edit_range_set(canonical);
    if actual == expected {
        GateOutcome::passed("expected-ranges", String::from("the range set matched"))
    } else {
        GateOutcome::failed(
            "expected-ranges",
            format!("the range set differed: expected {expected:?}, found {actual:?}"),
        )
    }
}

/// Steps 6, 7, and 8: apply, compare with `after/`, and check untouched bytes.
fn gate_rewritten(
    loaded: &LoadedFixtureTree,
    canonical: &spike_plan::CanonicalPlan,
) -> GateOutcome {
    let applied = match apply_canonical_plan(canonical, &loaded.before) {
        Ok(applied) => applied,
        Err(violation) => return GateOutcome::failed("rewritten", violation.to_string()),
    };
    let Some(after) = &loaded.after else {
        return GateOutcome::inconclusive(
            "rewritten",
            String::from("the fixture has no `after/` tree"),
        );
    };
    if &applied != after {
        return GateOutcome::failed(
            "rewritten",
            format!(
                "the rewritten source differs from `after/`: {}",
                first_difference(after, &applied)
            ),
        );
    }
    gate_untouched(loaded, &applied, canonical)
}

/// Step 8: the bytes outside the edited ranges are unchanged.
fn gate_untouched(
    loaded: &LoadedFixtureTree,
    applied: &SourceMap,
    canonical: &spike_plan::CanonicalPlan,
) -> GateOutcome {
    for file in &canonical.files {
        let Some(rewritten) = applied.get(&file.path) else {
            continue;
        };
        let Some(before) = loaded.before.get(&file.path) else {
            continue;
        };
        if let Err(violation) = untouched_bytes_preserved(before, rewritten, file) {
            return GateOutcome::failed("untouched-bytes", violation.to_string());
        }
    }
    GateOutcome::passed("rewritten", String::from("reproduced `after/` exactly"))
}

/// Return where `expected` and `actual` first differ, naming the file.
fn first_difference(expected: &SourceMap, actual: &SourceMap) -> String {
    for (path, text) in expected {
        let found = actual.get(path).map_or("", String::as_str);
        if found != text {
            let offset = text
                .bytes()
                .zip(found.bytes())
                .position(|(left, right)| left != right)
                .unwrap_or_else(|| text.len().min(found.len()));
            return format!("`{path}` differs at byte {offset}");
        }
    }
    String::from("a file is present in only one tree")
}

/// Step 10: the compiler outcomes a fixture's manifest records.
///
/// The pipeline records what the manifest declares. Producing them from a
/// real compiler needs `cargo`, which the determinism test binary runs; the
/// pipeline records the declaration so a report is complete without it.
pub(super) fn profile_outcomes(loaded: &LoadedFixtureTree) -> Vec<ProfileOutcome> {
    let Expectation::Success { compiles, .. } = &loaded.fixture.manifest.expect else {
        return Vec::new();
    };
    compiles
        .iter()
        .map(|expectation| ProfileOutcome {
            profile: expectation.profile.clone(),
            side: expectation.side.clone(),
            outcome: render_expected(expectation.outcome),
            codes: expectation.codes.clone(),
        })
        .collect()
}

/// Render an expected compile outcome as a word.
fn render_expected(outcome: crate::fixture::manifest::ExpectedCompile) -> String {
    match outcome {
        crate::fixture::manifest::ExpectedCompile::Accepted => String::from("accepted"),
        crate::fixture::manifest::ExpectedCompile::Rejected => String::from("rejected"),
        crate::fixture::manifest::ExpectedCompile::Inconclusive => String::from("inconclusive"),
    }
}
