//! Unit tests for the report module.
use super::*;
use crate::fixture::loader::load_corpus;

fn empty_probe() -> ProbeSummary {
    ProbeSummary {
        available: true,
        cause: String::new(),
        nll_flags: Vec::new(),
        polonius_flags: vec![String::from("-Zpolonius=next")],
    }
}

fn gate(name: &str, verdict: Verdict) -> GateOutcome { GateOutcome::new(name, verdict, "detail") }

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
    let report = build_report(
        &ReportHeader {
            backend: "double-replay",
            runs: 3,
            corpus: &corpus,
            toolchain_commit: "57d06900f",
            probe: &empty_probe(),
        },
        Vec::new(),
    );
    assert!(
        report.is_test_double,
        "a `double-` name must be recorded as a double"
    );
    let real = build_report(
        &ReportHeader {
            backend: "ast-grep",
            runs: 3,
            corpus: &corpus,
            toolchain_commit: "57d06900f",
            probe: &empty_probe(),
        },
        Vec::new(),
    );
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
    let report = build_report(
        &ReportHeader {
            backend: "double-replay",
            runs: 3,
            corpus: &corpus,
            toolchain_commit: "57d06900f",
            probe: &empty_probe(),
        },
        Vec::new(),
    );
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
    let report = build_report(
        &ReportHeader {
            backend: "double-replay",
            runs: 3,
            corpus: &corpus,
            toolchain_commit: "57d06900f",
            probe: &empty_probe(),
        },
        Vec::new(),
    );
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
    let report = build_report(
        &ReportHeader {
            backend: "double-replay",
            runs: 3,
            corpus: &corpus,
            toolchain_commit: "57d06900f",
            probe: &empty_probe(),
        },
        Vec::new(),
    );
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

/// The primary fixture corpus beside the spike's workspace manifest.
fn primary_corpus_root() -> camino::Utf8PathBuf {
    camino::Utf8PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(camino::Utf8Path::parent)
        .expect("the harness package sits two levels below the spike root")
        .join("fixtures")
}

#[test]
fn the_corpus_digest_is_a_pure_function_of_the_corpus() {
    let corpus = load_corpus(&primary_corpus_root()).expect("the primary corpus must load");
    assert_eq!(
        corpus.fixtures.len(),
        4,
        "the primary corpus must hold all four fixtures, or the digest test is vacuous"
    );
    assert_eq!(
        corpus_digest(&corpus),
        corpus_digest(&corpus),
        "the digest must be stable"
    );
}

#[test]
fn the_corpus_digest_changes_when_manifest_or_after_changes() {
    let corpus = load_corpus(&primary_corpus_root()).expect("the primary corpus must load");
    let original = corpus_digest(&corpus);

    let mut manifest_changed = corpus.clone();
    let first_manifest = manifest_changed
        .fixtures
        .first_mut()
        .expect("the corpus must hold at least one fixture");
    first_manifest.manifest_text.push_str("\n# edited\n");
    assert_ne!(
        corpus_digest(&manifest_changed),
        original,
        "a change to the manifest's raw text must change the corpus digest"
    );

    let mut after_changed = corpus;
    let first_after = after_changed
        .fixtures
        .first_mut()
        .expect("the corpus must hold at least one fixture");
    let after = first_after
        .after
        .as_mut()
        .expect("the first fixture must have an after tree");
    let key = after
        .keys()
        .next()
        .cloned()
        .expect("the after tree must hold at least one file");
    if let Some(text) = after.get_mut(&key) {
        text.push('\n');
    }
    assert_ne!(
        corpus_digest(&after_changed),
        original,
        "a change to the after tree must change the corpus digest"
    );
}

/// Return a report for `fixtures` at `runs` determinism runs.
fn report_with_fixtures(runs: usize, fixtures: Vec<FixtureReport>) -> SpikeReport {
    let corpus = LoadedCorpus {
        fixtures: Vec::new(),
    };
    build_report(
        &ReportHeader {
            backend: "double-replay",
            runs,
            corpus: &corpus,
            toolchain_commit: "57d06900f",
            probe: &empty_probe(),
        },
        fixtures,
    )
}

/// Return a report for an empty corpus at `runs` determinism runs.
fn empty_corpus_report(runs: usize) -> SpikeReport { report_with_fixtures(runs, Vec::new()) }

/// Return an otherwise eligible fixture report claiming `runs` runs.
fn eligible_fixture(runs: usize) -> FixtureReport {
    FixtureReport {
        fixture: String::from("own001"),
        confidence: SemanticConfidence::Mechanical,
        verified_files: 1,
        determinism_runs: runs,
        determinism_evidential: true,
        gates: vec![gate("determinism", Verdict::Passed)],
        profiles: Vec::new(),
    }
}

#[test]
fn an_empty_corpus_can_never_be_eligible() {
    for runs in [3, 100] {
        let report = empty_corpus_report(runs);
        assert!(
            !report.is_eligible(),
            "an empty corpus with {runs} runs must not produce eligible evidence"
        );
    }
}

#[test]
fn only_exactly_100_runs_can_make_a_report_eligible() {
    let eligible = report_with_fixtures(100, vec![eligible_fixture(100)]);
    assert!(
        eligible.is_eligible(),
        "a passing fixture with exactly 100 runs must be eligible"
    );
    for runs in [99, 101] {
        let report = report_with_fixtures(runs, vec![eligible_fixture(runs)]);
        assert!(
            !report.is_eligible(),
            "a report with {runs} runs must not be eligible"
        );
    }
}
