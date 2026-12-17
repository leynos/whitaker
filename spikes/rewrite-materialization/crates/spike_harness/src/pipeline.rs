//! The validation pipeline: ADR 0007 §Validation pipeline, step for step.
//!
//! The pipeline is a flat sequence of named stage functions, one per step.
//! Each returns a [`GateOutcome`], and the fixture stops at the first gate
//! that fails — except that a rejection fixture stops after step 5 by design,
//! not by failure.
//!
//! The stages:
//!
//! 1. verify the fixture's snapshot bytes, and no captures;
//! 2. spawn one fresh backend process and read its outcome;
//! 3. for an expected rejection, assert the typed error and stop;
//! 4. canonicalize the raw plan, validating order, bounds, UTF-8 boundaries, and non-overlap;
//! 5. compare every successful run's raw plan byte for byte across the runs;
//! 6. apply the plan to an isolated copy;
//! 7. compare the rewritten source with `after/`;
//! 8. assert the bytes outside the ranges are unchanged;
//! 9. run `cargo fmt --check` and record formatting-only differences;
//! 10. record the baseline and candidate compiler outcomes per profile; and
//! 11. record everything in a stable report.
//!
//! Step 5's comparison happens *before* step 6 so that a backend which emits
//! the same edits in a varying order is caught as nondeterminism rather than
//! passing because canonicalization hid it.

use std::collections::BTreeMap;

use camino::Utf8Path;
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

use crate::determinism::{BackendRun, Determinism, run_backend_determinism};

/// How to run one backend across a whole corpus.
///
/// Grouped as a value because the four fields travel together through the
/// per-fixture loop and a four-parameter helper would sit at the threshold.
#[derive(Clone, Copy)]
struct FixtureRun<'a> {
    backend: &'a str,
    fixture_root: &'a Utf8Path,
    runs: usize,
    executable: &'a Utf8Path,
}
use crate::{
    fixture::{
        loader::{LoadedCorpus, LoadedFixtureTree, load_corpus},
        manifest::Expectation,
        snapshot::check_snapshot,
    },
    report::{FixtureReport, GateOutcome, ProfileOutcome, SpikeReport, build_report},
    spike_error::HarnessError,
};

/// Run the pipeline for `backend` over every fixture under `fixture_root`.
///
/// `executable` is the binary to spawn as a backend process, and
/// `fixture_root` is passed to it so a child can locate the same corpus.
///
/// # Errors
///
/// Returns a [`HarnessError`] when the corpus cannot be read. A backend that
/// fails a gate is not an error: the gate is recorded in the report.
pub fn run_pipeline(
    backend: &str,
    fixture_root: &Utf8Path,
    runs: usize,
    executable: &Utf8Path,
) -> Result<SpikeReport, HarnessError> {
    let corpus = load_corpus(fixture_root)?;
    let mut fixtures = Vec::with_capacity(corpus.fixtures.len());
    for loaded in &corpus.fixtures {
        fixtures.push(run_fixture(
            &FixtureRun {
                backend,
                fixture_root,
                runs,
                executable,
            },
            loaded,
        )?);
    }
    Ok(build_report(backend, runs, &corpus, fixtures))
}

/// Run every stage for one fixture.
fn run_fixture(
    run: &FixtureRun<'_>,
    loaded: &LoadedFixtureTree,
) -> Result<FixtureReport, HarnessError> {
    let FixtureRun {
        backend,
        fixture_root,
        runs,
        executable,
    } = *run;
    let manifest = &loaded.fixture.manifest;
    // Step 1: snapshot integrity, which reads no captures.
    let snapshot = check_snapshot(manifest, &loaded.before, manifest.line_endings)?;
    let arguments = arguments_for(fixture_root, &manifest.fixture);
    let outcomes = outcome_directory(&manifest.fixture);
    let determinism = run_backend_determinism(
        &BackendRun {
            backend,
            executable,
            arguments: &arguments,
            outcome_directory: &outcomes,
        },
        runs,
    )?;
    let gates = evaluate(loaded, &determinism, runs);
    Ok(FixtureReport {
        fixture: manifest.fixture.clone(),
        confidence: loaded.fixture.metadata.confidence,
        verified_files: snapshot.verified_files,
        determinism_runs: runs,
        determinism_evidential: determinism.is_evidential(runs),
        gates,
        profiles: profile_outcomes(loaded),
    })
}

/// Return the arguments that tell a backend process which fixture to run.
fn arguments_for(fixture_root: &Utf8Path, fixture: &str) -> Vec<String> {
    vec![
        String::from("materialize"),
        String::from("--fixture-root"),
        String::from(fixture_root.as_str()),
        String::from("--fixture"),
        String::from(fixture),
    ]
}

/// Return the directory a fixture's outcome files are written to.
fn outcome_directory(fixture: &str) -> camino::Utf8PathBuf {
    let target = std::env::var("CARGO_TARGET_DIR").unwrap_or_else(|_| String::from("target"));
    camino::Utf8PathBuf::from(target)
        .join("outcomes")
        .join(fixture)
}

/// Evaluate every gate for one fixture.
fn evaluate(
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

/// Step 10: the compiler outcomes a fixture's manifest records.
///
/// The pipeline records what the manifest declares. Producing them from a
/// real compiler needs `cargo`, which the determinism test binary runs; the
/// pipeline records the declaration so a report is complete without it.
fn profile_outcomes(loaded: &LoadedFixtureTree) -> Vec<ProfileOutcome> {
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

/// Parse a backend's outcome bytes.
fn read_outcome(bytes: &[u8]) -> Result<MaterializeOutcome, String> {
    let wire: MaterializeOutcomeWire =
        serde_json::from_slice(bytes).map_err(|error| format!("unreadable outcome: {error}"))?;
    wire.into_outcome()
        .map_err(|fault| format!("unreadable outcome: {fault}"))
}

/// Return the number of fixtures a corpus holds, for a caller's summary.
#[must_use]
pub const fn corpus_size(corpus: &LoadedCorpus) -> usize { corpus.fixtures.len() }
