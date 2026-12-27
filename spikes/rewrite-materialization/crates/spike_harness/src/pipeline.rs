//! The validation pipeline: ADR 0007 §Validation pipeline, step for step.
//!
//! The pipeline is a flat sequence of named stage functions, one per step.
//! Each returns a [`GateOutcome`](crate::report::GateOutcome), and the fixture
//! stops at the first gate that fails — except that a rejection fixture stops
//! after step 5 by design, not by failure.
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

use camino::Utf8Path;

use crate::determinism::{BackendRun, run_backend_determinism};

mod gates;

use gates::{evaluate, profile_outcomes};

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
        snapshot::check_snapshot,
    },
    report::{FixtureReport, SpikeReport, build_report},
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
    let arguments = arguments_for(backend, fixture_root, &manifest.fixture);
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
fn arguments_for(backend: &str, fixture_root: &Utf8Path, fixture: &str) -> Vec<String> {
    vec![
        String::from("materialize"),
        String::from("--backend"),
        String::from(backend),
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

/// Return the number of fixtures a corpus holds, for a caller's summary.
#[must_use]
pub const fn corpus_size(corpus: &LoadedCorpus) -> usize { corpus.fixtures.len() }
