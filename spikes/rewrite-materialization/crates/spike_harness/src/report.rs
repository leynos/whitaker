//! The stable, machine-readable JSON report.
//!
//! ADR 0007 §Spike exit artefacts requires one, and §Mandatory gates makes
//! byte-stability part of the evidence: two runs of the same backend over the
//! same corpus must produce the same report, or a diff cannot be trusted to
//! mean a behaviour change.
//!
//! That rules out anything environmental. The report carries the toolchain
//! commit hash and fixture-relative paths, and never an absolute path, a host
//! triple, a wall-clock time, or a process identifier.
//!
//! The schema version is bumped by *removing or renaming* a field. Adding one
//! keeps it, so a later milestone can add measurements without invalidating
//! reports already reviewed.

use camino::Utf8Path;
use serde::{Deserialize, Serialize};
use spike_contract::SemanticConfidence;

use crate::{fixture::loader::LoadedCorpus, spike_error::HarnessError};

/// The report's schema version.
pub const SCHEMA_VERSION: u16 = 1;

/// One gate's result.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GateOutcome {
    /// The gate's name, stable across runs.
    pub gate: String,
    /// `passed`, `failed`, or `inconclusive`.
    pub verdict: Verdict,
    /// What was observed.
    pub detail: String,
    /// A note, such as `not_evidential`, when one applies.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
}

/// A gate's verdict.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    /// The gate held.
    Passed,
    /// The gate did not hold, and that is the backend's fault.
    Failed,
    /// The gate could not be evaluated, which is never the backend's fault.
    Inconclusive,
}

impl GateOutcome {
    /// Record a passed gate.
    #[must_use]
    pub fn passed(gate: impl Into<String>, detail: impl Into<String>) -> Self {
        Self::new(gate, Verdict::Passed, detail)
    }

    /// Record a failed gate.
    #[must_use]
    pub fn failed(gate: impl Into<String>, detail: impl Into<String>) -> Self {
        Self::new(gate, Verdict::Failed, detail)
    }

    /// Record an inconclusive gate.
    #[must_use]
    pub fn inconclusive(gate: impl Into<String>, detail: impl Into<String>) -> Self {
        Self::new(gate, Verdict::Inconclusive, detail)
    }

    /// Attach a note.
    #[must_use]
    pub fn with_note(mut self, note: impl Into<String>) -> Self {
        self.note = note.into();
        self
    }

    /// Construct a gate outcome.
    fn new(gate: impl Into<String>, verdict: Verdict, detail: impl Into<String>) -> Self {
        Self {
            gate: gate.into(),
            verdict,
            detail: detail.into(),
            note: String::new(),
        }
    }

    /// Return whether the gate held.
    #[must_use]
    pub const fn is_passed(&self) -> bool { matches!(self.verdict, Verdict::Passed) }
}

/// One compiler profile's recorded outcome for one side of a fixture.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileOutcome {
    /// `nll` or `polonius-next`.
    pub profile: String,
    /// `before` or `after`.
    pub side: String,
    /// `accepted`, `rejected`, or `inconclusive`.
    pub outcome: String,
    /// The error codes, which are empty unless the outcome is a rejection.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub codes: Vec<String>,
    /// The warning codes, sorted and de-duplicated.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warning_codes: Vec<String>,
    /// Why an outcome was inconclusive, when it was.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub cause: String,
}

/// What the capability probe found, recorded in every report.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProbeSummary {
    /// Whether both profiles were distinguishable.
    pub available: bool,
    /// Why not, when they were not.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub cause: String,
    /// The NLL profile's flags, empty on the pinned nightly.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub nll_flags: Vec<String>,
    /// The Polonius profile's flags.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub polonius_flags: Vec<String>,
}

impl ProbeSummary {
    /// Summarize a probe result.
    #[must_use]
    pub fn from_result(result: &crate::profile::ProbeResult) -> Self {
        match result {
            crate::profile::ProbeResult::Available { nll, polonius } => Self {
                available: true,
                cause: String::new(),
                nll_flags: nll.flags.clone(),
                polonius_flags: polonius.flags.clone(),
            },
            crate::profile::ProbeResult::Unavailable { cause } => Self {
                available: false,
                cause: cause.clone(),
                nll_flags: Vec::new(),
                polonius_flags: Vec::new(),
            },
        }
    }
}

/// One fixture's results.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FixtureReport {
    /// The fixture's identifier.
    pub fixture: String,
    /// The recipe's confidence, carried unchanged from the manifest.
    pub confidence: SemanticConfidence,
    /// How many files step 1 verified.
    pub verified_files: usize,
    /// How many determinism runs were performed.
    pub determinism_runs: usize,
    /// Whether that run count is the evidential one.
    pub determinism_evidential: bool,
    /// Every gate, in pipeline order.
    pub gates: Vec<GateOutcome>,
    /// The recorded compiler outcomes, per profile and side.
    pub profiles: Vec<ProfileOutcome>,
}

impl FixtureReport {
    /// Return whether every gate passed.
    #[must_use]
    pub fn all_gates_passed(&self) -> bool { self.gates.iter().all(GateOutcome::is_passed) }

    /// Return the first gate that did not pass.
    #[must_use]
    pub fn first_failure(&self) -> Option<&GateOutcome> {
        self.gates.iter().find(|gate| !gate.is_passed())
    }

    /// Return whether this fixture is eligible evidence for a backend.
    ///
    /// A short determinism run is recorded as a passed gate with a
    /// `not_evidential` note so tests can use three runs, but it can never
    /// make a backend eligible (decision `D11`).
    #[must_use]
    pub fn is_eligible(&self) -> bool { self.determinism_evidential && self.all_gates_passed() }
}

/// The whole run's report.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpikeReport {
    /// The report schema version.
    pub schema_version: u16,
    /// The backend's registry name.
    pub backend: String,
    /// Whether the backend is a test double.
    pub is_test_double: bool,
    /// The determinism run count the pipeline used.
    pub determinism_runs: usize,
    /// The compiler commit hash the run was made under, when known.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub toolchain_commit: String,
    /// The capability probe's result.
    pub probe: ProbeSummary,
    /// A digest over every manifest and source file, so two reports can be
    /// shown to describe the same corpus.
    pub corpus_digest: String,
    /// One entry per fixture, in manifest order.
    pub fixtures: Vec<FixtureReport>,
    /// Reserved for 14.1.3's dependency measurements.
    #[serde(default)]
    pub dependencies: serde_json::Value,
    /// Reserved for 14.1.3's timing and footprint measurements.
    #[serde(default)]
    pub metrics: serde_json::Value,
}

impl SpikeReport {
    /// Return whether every fixture passed every gate.
    #[must_use]
    pub fn all_gates_passed(&self) -> bool {
        self.fixtures.iter().all(FixtureReport::all_gates_passed)
    }

    /// Return the first failing gate across the whole run, with its fixture.
    #[must_use]
    pub fn first_failure(&self) -> Option<(&str, &GateOutcome)> {
        self.fixtures.iter().find_map(|fixture| {
            fixture
                .first_failure()
                .map(|gate| (fixture.fixture.as_str(), gate))
        })
    }

    /// Return whether the report can make the backend eligible.
    ///
    /// Every fixture must pass every gate and carry evidential determinism
    /// runs. The CLI uses this rather than [`Self::all_gates_passed`] so a
    /// short or extended `--runs` test count cannot report a passing
    /// comparison: the plan requires exactly
    /// [`crate::determinism::EVIDENTIAL_RUNS`] fresh processes per fixture.
    #[must_use]
    pub fn is_eligible(&self) -> bool {
        !self.fixtures.is_empty()
            && self.determinism_runs == crate::determinism::EVIDENTIAL_RUNS
            && self.fixtures.iter().all(FixtureReport::is_eligible)
    }
}

/// The run-wide fields a report carries besides its per-fixture entries.
pub struct ReportHeader<'a> {
    /// The backend's registry name.
    pub backend: &'a str,
    /// The determinism run count the pipeline used.
    pub runs: usize,
    /// The loaded corpus the report describes.
    pub corpus: &'a LoadedCorpus,
    /// The compiler commit hash the run was made under, when known.
    pub toolchain_commit: &'a str,
    /// The capability probe's result.
    pub probe: &'a ProbeSummary,
}

/// Build the report for a completed run.
#[must_use]
pub fn build_report(header: &ReportHeader<'_>, fixtures: Vec<FixtureReport>) -> SpikeReport {
    SpikeReport {
        schema_version: SCHEMA_VERSION,
        backend: String::from(header.backend),
        is_test_double: spike_contract::is_test_double(header.backend),
        determinism_runs: header.runs,
        toolchain_commit: String::from(header.toolchain_commit),
        probe: header.probe.clone(),
        corpus_digest: corpus_digest(header.corpus),
        fixtures,
        dependencies: serde_json::Value::Object(serde_json::Map::new()),
        metrics: serde_json::Value::Object(serde_json::Map::new()),
    }
}

/// Return a digest over everything in `corpus`: every fixture's raw manifest
/// text and every source file in both `before/` and `after/`.
///
/// It is built by walking the corpus in path order and hashing each file's
/// digest into one accumulator, so it is a pure function of the corpus and
/// independent of the host it was computed on. Hashing the manifest's raw text
/// rather than its parsed fields means an edit to any manifest value changes
/// the digest even if the parsed intent does not.
fn corpus_digest(corpus: &LoadedCorpus) -> String {
    let mut accumulated = String::new();
    for loaded in &corpus.fixtures {
        append_fixture_digest(&mut accumulated, loaded);
    }
    spike_contract::Sha256Digest::of_bytes(accumulated.as_bytes()).to_string()
}

/// Append one fixture's manifest and source-tree digests to `accumulated`.
fn append_fixture_digest(
    accumulated: &mut String,
    loaded: &crate::fixture::loader::LoadedFixtureTree,
) {
    accumulated.push_str(&loaded.fixture.manifest.fixture);
    accumulated.push('\n');
    accumulated.push_str("manifest\u{0}");
    append_digest(accumulated, &loaded.manifest_text);
    append_side_digest(accumulated, "before", &loaded.before);
    if let Some(after) = &loaded.after {
        append_side_digest(accumulated, "after", after);
    }
}

/// Append every file of one source tree, tagged with its side name.
fn append_side_digest(accumulated: &mut String, side: &str, sources: &spike_contract::SourceMap) {
    for (path, text) in sources {
        accumulated.push_str(side);
        accumulated.push('\u{0}');
        accumulated.push_str(path.as_str());
        accumulated.push('\u{0}');
        append_digest(accumulated, text);
    }
}

/// Append one text's digest and a line separator.
fn append_digest(accumulated: &mut String, text: &str) {
    accumulated.push_str(&spike_contract::Sha256Digest::of_bytes(text.as_bytes()).to_string());
    accumulated.push('\n');
}

/// Serialize `report` and write it to `path`.
///
/// The serialization is stable: struct fields are written in declaration
/// order and sequences in element order, so two runs over the same corpus
/// produce identical bytes.
///
/// # Errors
///
/// Returns [`HarnessError::Write`] when the file cannot be written, and
/// [`HarnessError::MalformedOutcome`] when serialization fails.
pub fn write(path: &Utf8Path, report: &SpikeReport) -> Result<(), HarnessError> {
    let text =
        serde_json::to_string_pretty(report).map_err(|error| HarnessError::MalformedOutcome {
            backend: report.backend.clone(),
            message: format!("cannot serialize the report: {error}"),
        })?;
    if let Some(parent) = path.parent()
        && !parent.as_str().is_empty()
    {
        std::fs::create_dir_all(parent).map_err(|error| HarnessError::write(parent, error))?;
    }
    std::fs::write(path, format!("{text}\n")).map_err(|error| HarnessError::write(path, error))
}

#[cfg(test)]
#[path = "report_tests.rs"]
mod tests;
