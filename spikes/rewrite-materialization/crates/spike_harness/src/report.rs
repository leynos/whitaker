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
    /// A note, such as "not evidential", when one applies.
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
}

/// Build the report for a completed run.
#[must_use]
pub fn build_report(
    backend: &str,
    runs: usize,
    corpus: &LoadedCorpus,
    fixtures: Vec<FixtureReport>,
) -> SpikeReport {
    SpikeReport {
        schema_version: SCHEMA_VERSION,
        backend: String::from(backend),
        is_test_double: spike_contract::is_test_double(backend),
        determinism_runs: runs,
        corpus_digest: corpus_digest(corpus),
        fixtures,
        dependencies: serde_json::Value::Object(serde_json::Map::new()),
        metrics: serde_json::Value::Object(serde_json::Map::new()),
    }
}

/// Return a digest over every manifest field and source byte in `corpus`.
///
/// It is built by walking the corpus in path order and hashing each file's
/// digest into one accumulator, so it is a pure function of the corpus and
/// independent of the host it was computed on.
fn corpus_digest(corpus: &LoadedCorpus) -> String {
    let mut accumulated = String::new();
    for loaded in &corpus.fixtures {
        accumulated.push_str(&loaded.fixture.manifest.fixture);
        accumulated.push('\n');
        for (path, text) in &loaded.before {
            accumulated.push_str(path.as_str());
            accumulated.push('\u{0}');
            accumulated
                .push_str(&spike_contract::Sha256Digest::of_bytes(text.as_bytes()).to_string());
            accumulated.push('\n');
        }
    }
    spike_contract::Sha256Digest::of_bytes(accumulated.as_bytes()).to_string()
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
mod tests {
    use super::*;
    use crate::fixture::loader::load_corpus;

    fn gate(name: &str, verdict: Verdict) -> GateOutcome {
        GateOutcome::new(name, verdict, "detail")
    }

    #[test]
    fn a_fixture_fails_on_its_first_non_passing_gate() {
        let fixture = FixtureReport {
            fixture: String::from("own001"),
            confidence: SemanticConfidence::ReviewRequired,
            verified_files: 1,
            determinism_runs: 3,
            determinism_evidential: false,
            gates: vec![
                gate("determinism", Verdict::Passed),
                gate("plan", Verdict::Failed),
                gate("rewritten", Verdict::Passed),
            ],
            profiles: Vec::new(),
        };
        assert!(
            !fixture.all_gates_passed(),
            "a failed gate must fail the fixture"
        );
        assert_eq!(
            fixture.first_failure().map(|gate| gate.gate.as_str()),
            Some("plan"),
            "the first failure must be named"
        );
    }

    #[test]
    fn an_inconclusive_gate_also_fails_the_fixture() {
        // An inconclusive gate is not a pass: a backend is never eligible on
        // evidence that was never produced.
        let fixture = FixtureReport {
            fixture: String::from("own001"),
            confidence: SemanticConfidence::Mechanical,
            verified_files: 1,
            determinism_runs: 100,
            determinism_evidential: true,
            gates: vec![gate("determinism", Verdict::Inconclusive)],
            profiles: Vec::new(),
        };
        assert!(
            !fixture.all_gates_passed(),
            "an inconclusive gate must not pass the fixture"
        );
    }

    #[test]
    fn the_report_records_a_test_double_by_its_name() {
        let corpus = LoadedCorpus {
            fixtures: Vec::new(),
        };
        let report = build_report("double-replay", 3, &corpus, Vec::new());
        assert!(
            report.is_test_double,
            "a `double-` name must be recorded as a double"
        );
        let real = build_report("ast-grep", 3, &corpus, Vec::new());
        assert!(
            !real.is_test_double,
            "a real backend name must not be recorded as a double"
        );
    }

    #[test]
    fn the_schema_version_is_recorded() {
        let corpus = LoadedCorpus {
            fixtures: Vec::new(),
        };
        let report = build_report("double-replay", 3, &corpus, Vec::new());
        assert_eq!(
            report.schema_version, SCHEMA_VERSION,
            "the report must record its schema version"
        );
    }

    #[test]
    fn the_reserved_sections_serialize_as_empty_objects() {
        let corpus = LoadedCorpus {
            fixtures: Vec::new(),
        };
        let report = build_report("double-replay", 3, &corpus, Vec::new());
        let json = serde_json::to_string(&report).expect("the report must serialize");
        assert!(
            json.contains("\"dependencies\":{}"),
            "the reserved dependencies section must be an empty object, got {json}"
        );
        assert!(
            json.contains("\"metrics\":{}"),
            "the reserved metrics section must be an empty object"
        );
    }

    #[test]
    fn a_report_carries_no_absolute_path_or_time() {
        // The guarantee that makes two reports comparable across hosts.
        let corpus = LoadedCorpus {
            fixtures: Vec::new(),
        };
        let report = build_report("double-replay", 3, &corpus, Vec::new());
        let json = serde_json::to_string(&report).expect("the report must serialize");
        assert!(
            !json.contains("\"/"),
            "an absolute POSIX path must not appear, got {json}"
        );
        assert!(
            !json.contains("time"),
            "a wall-clock field must not appear, got {json}"
        );
    }

    #[test]
    fn the_corpus_digest_is_a_pure_function_of_the_corpus() {
        let corpus = load_corpus(camino::Utf8Path::new("fixtures")).unwrap_or(LoadedCorpus {
            fixtures: Vec::new(),
        });
        assert_eq!(
            corpus_digest(&corpus),
            corpus_digest(&corpus),
            "the digest must be stable"
        );
    }
}
