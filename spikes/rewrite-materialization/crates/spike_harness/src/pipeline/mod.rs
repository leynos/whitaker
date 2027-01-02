//! The validation pipeline: ADR 0007 §Validation pipeline, step for step.
//!
//! The pipeline is a flat sequence of named stage functions, one per step.
//! Each returns a [`crate::report::GateOutcome`], and the fixture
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
//!
//! Step 10 compiles each fixture's baseline and candidate under the profiles
//! the manifest requests, using the capability probe's selected flags. A probe
//! that cannot distinguish the profiles makes the compiler gate inconclusive,
//! never a pass.

use camino::Utf8Path;

use crate::{
    determinism::{BackendRun, Determinism, run_backend_determinism},
    fixture::{
        loader::{LoadedCorpus, LoadedFixtureTree, load_corpus},
        manifest::Expectation,
        snapshot::check_snapshot,
    },
    profile::{CommandExecutor, ToolchainProbe, probe_with_expected},
    report::{FixtureReport, GateOutcome, ProbeSummary, ReportHeader, SpikeReport, build_report},
    spike_error::HarnessError,
};

mod compiler_gate;
mod formatting;
mod gates;

use compiler_gate::gate_compiler;
use formatting::gate_formatting;
use gates::{apply_and_check, canonical_and_expected_ranges, gate_determinism, gate_rejection};

/// How to run one backend across a whole corpus.
#[derive(Clone, Copy)]
pub struct PipelineInputs<'a> {
    /// The backend's registry name.
    pub backend: &'a str,
    /// The corpus root holding fixture directories.
    pub fixture_root: &'a Utf8Path,
    /// How many fresh backend processes each fixture gets.
    pub runs: usize,
    /// The binary to spawn as a backend process.
    pub executable: &'a Utf8Path,
    /// The directory under which per-fixture outcome files are written.
    pub outcome_root: &'a Utf8Path,
}

/// Run the pipeline for `inputs` over every fixture under its fixture root.
///
/// `executor` is the compiler seam; production supplies a
/// [`crate::profile::CargoExecutor`] built from the CLI composition root, and
/// tests supply a fake. No environment variable is read here.
///
/// # Errors
///
/// Returns a [`HarnessError`] when the corpus cannot be read or the compiler
/// cannot be run. A backend that fails a gate is not an error: the gate is
/// recorded in the report.
pub fn run_pipeline<E: CommandExecutor>(
    inputs: &PipelineInputs<'_>,
    executor: &mut E,
) -> Result<SpikeReport, HarnessError> {
    let corpus = load_corpus(inputs.fixture_root)?;
    let expected = expected_identities(&corpus);
    // The probe packages are written before the read-only identity query and
    // the first compile, so the package write step is explicit at this
    // boundary; the probe then compiles the packages, creating target
    // directories under the executor's run root.
    executor.prepare_probe()?;
    let toolchain = probe_with_expected(executor, &expected)?;
    let mut fixtures = Vec::with_capacity(corpus.fixtures.len());
    for loaded in &corpus.fixtures {
        fixtures.push(run_fixture(inputs, loaded, &toolchain, executor)?);
    }
    let commit = toolchain.commit.clone().unwrap_or_default();
    let probe = ProbeSummary::from_result(&toolchain.result);
    let header = ReportHeader {
        backend: inputs.backend,
        runs: inputs.runs,
        corpus: &corpus,
        toolchain_commit: &commit,
        probe: &probe,
    };
    Ok(build_report(&header, fixtures))
}

/// Return every fixture identifier and required toolchain commit.
fn expected_identities(corpus: &LoadedCorpus) -> Vec<(String, String)> {
    corpus
        .fixtures
        .iter()
        .map(|loaded| {
            (
                loaded.fixture.manifest.fixture.clone(),
                loaded.fixture.manifest.compiler_identity.clone(),
            )
        })
        .collect()
}

/// Run every stage for one fixture, stopping at its first failed gate.
fn run_fixture<E: CommandExecutor>(
    inputs: &PipelineInputs<'_>,
    loaded: &LoadedFixtureTree,
    toolchain: &ToolchainProbe,
    executor: &mut E,
) -> Result<FixtureReport, HarnessError> {
    let manifest = &loaded.fixture.manifest;
    // Step 1: snapshot integrity, which reads no captures.
    let snapshot = check_snapshot(manifest, &loaded.before, manifest.line_endings)?;
    let arguments = arguments_for(inputs.backend, inputs.fixture_root, &manifest.fixture);
    let outcomes = inputs.outcome_root.join(&manifest.fixture);
    let determinism = run_backend_determinism(
        &BackendRun {
            backend: inputs.backend,
            executable: inputs.executable,
            arguments: &arguments,
            outcome_directory: &outcomes,
        },
        inputs.runs,
    )?;
    let mut gates = vec![gate_determinism(&determinism, inputs.runs)];
    let mut profiles = Vec::new();
    if gates.iter().all(GateOutcome::is_passed) {
        match &manifest.expect {
            Expectation::BackendRejection { .. } => {
                gates.push(gate_rejection(loaded, &determinism));
            }
            Expectation::Success { .. } => {
                let mut stage = SuccessStage {
                    loaded,
                    determinism: &determinism,
                    toolchain,
                    executor,
                };
                profiles = run_success_stages(&mut stage, &mut gates)?;
            }
        }
    }
    truncate_at_failure(&mut gates);
    Ok(FixtureReport {
        fixture: manifest.fixture.clone(),
        confidence: loaded.fixture.metadata.confidence,
        verified_files: snapshot.verified_files,
        determinism_runs: inputs.runs,
        determinism_evidential: determinism.is_evidential(inputs.runs),
        gates,
        profiles,
    })
}

/// The shared inputs for a success fixture's later stages.
struct SuccessStage<'a, E: CommandExecutor> {
    /// The loaded fixture.
    loaded: &'a LoadedFixtureTree,
    /// The determinism comparison that produced the agreed outcome.
    determinism: &'a Determinism,
    /// The probed toolchain and profiles.
    toolchain: &'a ToolchainProbe,
    /// The compiler seam.
    executor: &'a mut E,
}

/// Run steps 4 through 10 for a success fixture, stopping at the first failure.
fn run_success_stages<E: CommandExecutor>(
    stage: &mut SuccessStage<'_, E>,
    gates: &mut Vec<GateOutcome>,
) -> Result<Vec<crate::report::ProfileOutcome>, HarnessError> {
    let canonical = match canonical_and_expected_ranges(stage.loaded, stage.determinism) {
        Ok((stage_gates, canonical)) => {
            gates.extend(stage_gates);
            canonical
        }
        Err(stage_gates) => {
            gates.extend(stage_gates);
            return Ok(Vec::new());
        }
    };
    let applied = match apply_and_check(stage.loaded, &canonical) {
        Ok((stage_gates, applied)) => {
            gates.extend(stage_gates);
            applied
        }
        Err(stage_gates) => {
            gates.extend(stage_gates);
            return Ok(Vec::new());
        }
    };
    let formatting = gate_formatting(
        &mut *stage.executor,
        &stage.loaded.fixture.manifest.fixture,
        &applied,
    )?;
    let formatting_passed = formatting.iter().all(GateOutcome::is_passed);
    gates.extend(formatting);
    if !formatting_passed {
        return Ok(Vec::new());
    }
    let (recorded, compiler_gates) = gate_compiler(
        &mut *stage.executor,
        stage.loaded,
        stage.toolchain,
        &applied,
    )?;
    gates.extend(compiler_gates);
    Ok(recorded)
}

/// Drop any gates after the first non-passing one, enforcing "stop at the
/// first failed gate" even when a stage evaluates several gates at once.
fn truncate_at_failure(gates: &mut Vec<GateOutcome>) {
    if let Some(index) = gates.iter().position(|gate| !gate.is_passed()) {
        gates.truncate(index.saturating_add(1));
    }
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

/// Return the number of fixtures a corpus holds, for a caller's summary.
#[must_use]
pub const fn corpus_size(corpus: &LoadedCorpus) -> usize { corpus.fixtures.len() }
