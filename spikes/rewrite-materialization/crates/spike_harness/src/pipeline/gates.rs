//! Gate evaluation for the validation pipeline.
//!
//! Each gate is a small function returning a [`GateOutcome`]; the parent
//! orchestrates fixture loading, determinism runs, and the compiler stages.
//! Every stage stops the fixture at its first non-passing gate.

use std::collections::BTreeMap;

use spike_contract::{
    ByteRange,
    CaptureName,
    MaterializeOutcome,
    MaterializeOutcomeWire,
    SourceMap,
    WorkspaceRelativePath,
};
use spike_plan::{
    CanonicalPlan,
    apply_canonical_plan,
    canonicalize_plan,
    edit_range_set,
    untouched_bytes_preserved,
};

use crate::{
    determinism::Determinism,
    diff::unified_diff,
    fixture::{loader::LoadedFixtureTree, manifest::Expectation},
    profile::CommandExecutor,
    report::GateOutcome,
    spike_error::HarnessError,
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
pub(super) fn read_outcome(bytes: &[u8]) -> Result<MaterializeOutcome, String> {
    let wire: MaterializeOutcomeWire =
        serde_json::from_slice(bytes).map_err(|error| format!("unreadable outcome: {error}"))?;
    wire.into_outcome()
        .map_err(|fault| format!("unreadable outcome: {fault}"))
}

/// Step 5: determinism.
pub(super) fn gate_determinism(determinism: &Determinism, runs: usize) -> GateOutcome {
    match determinism {
        Determinism::Agreed { runs: agreed, .. } => {
            GateOutcome::passed("determinism", format!("{agreed} runs agreed")).with_note(
                if determinism.is_evidential(runs) {
                    String::new()
                } else {
                    format!("not_evidential: {runs} runs, 100 required")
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
        Determinism::Failed {
            runs: failed,
            exit_status,
        } => GateOutcome::failed(
            "determinism",
            format!("exited abnormally: {exit_status} after {failed} run(s)"),
        ),
    }
}

/// Step 3: assert the rejection a fixture expects.
///
/// The gate checks the typed error and the bounded diagnostic together: the
/// diagnostic's key, capture, and path must match the manifest, and it must
/// equal the diagnostic the typed error renders. A backend cannot pass by
/// naming the right key for the wrong capture or path.
pub(super) fn gate_rejection(loaded: &LoadedFixtureTree, determinism: &Determinism) -> GateOutcome {
    let Expectation::BackendRejection {
        diagnostic_key,
        capture,
        path,
    } = &loaded.fixture.manifest.expect
    else {
        return GateOutcome::inconclusive(
            "rejection",
            String::from("the manifest does not declare a rejection"),
        );
    };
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
        Ok(MaterializeOutcome::Rejected {
            error, diagnostic, ..
        }) => {
            let expected = ExpectedRejection {
                key: diagnostic_key,
                capture,
                path: path.as_deref(),
            };
            check_rejection(&expected, &error.stable_diagnostic(), &diagnostic)
        }
    }
}

/// The manifest's expected rejection for one fixture.
struct ExpectedRejection<'a> {
    /// The expected diagnostic key.
    key: &'a str,
    /// The expected capture name.
    capture: &'a str,
    /// The expected workspace-relative path, when the manifest names one.
    path: Option<&'a str>,
}

/// Check a rejection's diagnostic against the manifest and the typed error.
fn check_rejection(
    expected: &ExpectedRejection<'_>,
    rendered: &spike_contract::StableDiagnostic,
    diagnostic: &spike_contract::StableDiagnostic,
) -> GateOutcome {
    if rendered != diagnostic {
        return GateOutcome::failed(
            "rejection",
            format!(
                "the typed error renders `{}` but the diagnostic says `{}`",
                rendered.key, diagnostic.key
            ),
        );
    }
    let capture = CaptureName::parse(expected.capture).ok();
    let path = match expected.path {
        Some(raw) => match WorkspaceRelativePath::new(raw) {
            Ok(parsed) => Some(parsed),
            Err(fault) => {
                return GateOutcome::failed(
                    "rejection",
                    format!("the manifest path `{raw}` is invalid: {fault}"),
                );
            }
        },
        None => None,
    };
    if diagnostic.key != expected.key {
        return GateOutcome::failed(
            "rejection",
            format!(
                "rejected with `{}`, expected `{}`",
                diagnostic.key, expected.key
            ),
        );
    }
    if diagnostic.capture != capture {
        return GateOutcome::failed(
            "rejection",
            format!(
                "rejected with capture {:?}, expected {:?}",
                diagnostic.capture, capture
            ),
        );
    }
    if diagnostic.path != path {
        return GateOutcome::failed(
            "rejection",
            format!(
                "rejected with path {:?}, expected {:?}",
                diagnostic.path, path
            ),
        );
    }
    GateOutcome::passed(
        "rejection",
        format!(
            "rejected with `{}` for capture `{}`{}",
            expected.key,
            expected.capture,
            expected
                .path
                .map_or_else(String::new, |found| format!(" at `{found}`"))
        ),
    )
}

/// Steps 4 and expected-ranges for a success fixture.
///
/// Returns the canonical plan on success, or the failed gates that stopped the
/// fixture. The range set is compared before application, as ADR 0007
/// requires.
pub(super) fn canonical_and_expected_ranges(
    loaded: &LoadedFixtureTree,
    determinism: &Determinism,
) -> Result<(Vec<GateOutcome>, CanonicalPlan), Vec<GateOutcome>> {
    let Some(bytes) = determinism.reference_bytes() else {
        return Err(vec![GateOutcome::inconclusive(
            "plan",
            String::from("no agreed outcome to read"),
        )]);
    };
    let plan = match read_outcome(bytes) {
        Ok(MaterializeOutcome::Planned { raw_plan, .. }) => raw_plan,
        Ok(MaterializeOutcome::Rejected {
            error, diagnostic, ..
        }) => {
            return Err(vec![GateOutcome::failed(
                "plan",
                format!(
                    "the backend rejected the intent with `{}`: {error}",
                    diagnostic.key
                ),
            )]);
        }
        Err(message) => return Err(vec![GateOutcome::failed("plan", message)]),
    };
    let declared = loaded.fixture.intent.declared_paths();
    let canonical = match canonicalize_plan(&plan, &declared, &loaded.before) {
        Ok(canonical) => canonical,
        Err(violation) => {
            return Err(vec![GateOutcome::failed(
                "plan",
                format!("{} (`{}`)", violation, violation.diagnostic_key()),
            )]);
        }
    };
    let plan_gate = GateOutcome::passed(
        "plan",
        format!("{} edits canonicalized", canonical.edit_count()),
    );
    let range_gate = gate_expected_ranges(loaded, &canonical);
    if range_gate.is_passed() {
        Ok((vec![plan_gate, range_gate], canonical))
    } else {
        Err(vec![plan_gate, range_gate])
    }
}

/// The exact expected range-set comparison, before any application.
fn gate_expected_ranges(loaded: &LoadedFixtureTree, canonical: &CanonicalPlan) -> GateOutcome {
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
pub(super) fn apply_and_check(
    loaded: &LoadedFixtureTree,
    canonical: &CanonicalPlan,
) -> Result<(Vec<GateOutcome>, SourceMap), Vec<GateOutcome>> {
    let applied = match apply_canonical_plan(canonical, &loaded.before) {
        Ok(applied) => applied,
        Err(violation) => {
            return Err(vec![GateOutcome::failed(
                "rewritten",
                violation.to_string(),
            )]);
        }
    };
    let Some(after) = &loaded.after else {
        return Err(vec![GateOutcome::inconclusive(
            "rewritten",
            String::from("the fixture has no `after/` tree"),
        )]);
    };
    if &applied != after {
        let diff = unified_diff(after, &applied);
        return Err(vec![GateOutcome::failed(
            "rewritten",
            format!("the rewritten source differs from `after/`:\n{diff}"),
        )]);
    }
    let rewritten_gate =
        GateOutcome::passed("rewritten", String::from("reproduced `after/` exactly"));
    let untouched_gate = gate_untouched(loaded, &applied, canonical);
    if untouched_gate.is_passed() {
        Ok((vec![rewritten_gate, untouched_gate], applied))
    } else {
        Err(vec![rewritten_gate, untouched_gate])
    }
}

/// Step 8: the bytes outside the edited ranges are unchanged.
fn gate_untouched(
    loaded: &LoadedFixtureTree,
    applied: &SourceMap,
    canonical: &CanonicalPlan,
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
    GateOutcome::passed(
        "untouched-bytes",
        String::from("bytes outside edited ranges unchanged"),
    )
}

/// Step 9: run the formatter over the rewritten copy.
///
/// Formatting-only differences are recorded in the gate detail as diagnostics
/// and do not fail the fixture; malformed Rust is a hard failure.
pub(super) fn gate_formatting<E: CommandExecutor>(
    executor: &mut E,
    fixture: &str,
    applied: &SourceMap,
) -> Result<Vec<GateOutcome>, HarnessError> {
    let report = executor.check_formatting(&format!("{fixture}-format"), applied)?;
    let Some(exit_code) = report.exit_code else {
        return Ok(vec![GateOutcome::inconclusive(
            "formatting",
            String::from("the formatter could not be run"),
        )]);
    };
    if exit_code == 0 {
        return Ok(vec![GateOutcome::passed(
            "formatting",
            String::from("no formatting differences"),
        )]);
    }
    if !report.stderr.trim().is_empty() {
        return Ok(vec![GateOutcome::failed(
            "formatting",
            format!("malformed Rust: {}", first_line(&report.stderr)),
        )]);
    }
    if report.stdout.trim().is_empty() {
        return Ok(vec![GateOutcome::failed(
            "formatting",
            format!("the formatter exited {exit_code} without diagnostics"),
        )]);
    }
    Ok(vec![
        GateOutcome::passed(
            "formatting",
            format!(
                "formatting-only differences recorded as diagnostics: {}",
                first_line(&report.stdout)
            ),
        )
        .with_note(String::from("formatting does not affect eligibility")),
    ])
}

/// Return the first line of `text`, trimmed.
fn first_line(text: &str) -> String { String::from(text.lines().next().unwrap_or_default().trim()) }
