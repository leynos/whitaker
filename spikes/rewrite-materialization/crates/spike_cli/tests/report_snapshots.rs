//! Snapshot and stability tests for the comparison report and unified diff.
//!
//! The snapshots are paired with semantic assertions on the gate outcomes, so
//! refreshing a snapshot after an intentional change cannot silently hide a
//! gate that started failing or stopped running.

#![expect(
    clippy::expect_used,
    reason = "test-binary fixtures construct literal paths and compile-time constants"
)]

use camino::Utf8PathBuf;
use spike_harness::{
    diff::unified_diff,
    fixture::loader::load_fixture,
    pipeline::{PipelineInputs, run_pipeline},
    report::SpikeReport,
};

mod support;

use support::{FakeExecutor, PINNED_COMMIT, executable, fixture_root};

/// The stable placeholder recorded for the toolchain commit in the snapshot.
const COMMIT_PLACEHOLDER: &str = "[commit]";

/// The stable placeholder recorded for the corpus digest in the snapshot.
const DIGEST_PLACEHOLDER: &str = "[sha256]";

/// A scratch directory under the build target, isolated by test name.
fn scratch(test: &str) -> Utf8PathBuf {
    let base = std::env::var("CARGO_TARGET_DIR")
        .map_or_else(|_| Utf8PathBuf::from("target"), Utf8PathBuf::from);
    base.join("snapshots").join(test)
}

/// Run the pipeline against the primary corpus with a faithful double.
fn run_faithful_pipeline(test: &str) -> SpikeReport {
    let outcome_root = scratch(test).join("outcomes");
    run_pipeline(
        &PipelineInputs {
            backend: "double-replay",
            fixture_root: &fixture_root(),
            runs: 3,
            executable: &executable(),
            outcome_root: &outcome_root,
        },
        &mut FakeExecutor,
    )
    .expect("the pipeline must run over the primary corpus")
}

/// Return the report's pretty JSON text.
fn render(report: &SpikeReport) -> String {
    serde_json::to_string_pretty(report).expect("the report must serialize")
}

/// Assert the report records the pinned commit and a lowercase SHA-256 digest.
fn assert_report_identity_is_well_formed(report: &SpikeReport) {
    assert_eq!(
        report.toolchain_commit, PINNED_COMMIT,
        "the report must record the pinned toolchain commit"
    );
    let is_lower_hex = report
        .corpus_digest
        .bytes()
        .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'));
    assert!(
        report.corpus_digest.len() == 64 && is_lower_hex,
        "the corpus digest must be 64 lowercase hex characters, got `{}`",
        report.corpus_digest
    );
}

/// Replace the volatile commit and digest with stable snapshot placeholders.
fn redact_volatile_values(rendered: &str, report: &SpikeReport) -> String {
    rendered
        .replace(&report.toolchain_commit, COMMIT_PLACEHOLDER)
        .replace(&report.corpus_digest, DIGEST_PLACEHOLDER)
}

/// Assert every fixture passed every gate and recorded a short run honestly.
fn assert_faithful_report_passes(report: &SpikeReport) {
    assert!(
        report.all_gates_passed(),
        "a faithful backend must pass every fixture gate: {:?}",
        report.first_failure()
    );
    assert!(
        !report.is_eligible(),
        "three determinism runs cannot make a report eligible"
    );
    assert_eq!(
        report.fixtures.len(),
        4,
        "the primary corpus must hold all four fixtures"
    );
    for fixture in &report.fixtures {
        assert_fixture_passed_honestly(fixture);
    }
}

/// Assert one fixture passed every gate, ran for the required gates, and
/// recorded its short run count without claiming evidential status.
fn assert_fixture_passed_honestly(fixture: &spike_harness::report::FixtureReport) {
    assert!(
        fixture.all_gates_passed(),
        "`{}` must pass every gate: {:?}",
        fixture.fixture,
        fixture.first_failure()
    );
    assert_eq!(
        fixture.determinism_runs, 3,
        "`{}` must record the short run count, not a default",
        fixture.fixture
    );
    assert!(
        !fixture.determinism_evidential,
        "`{}` must not mark three runs evidential",
        fixture.fixture
    );
    for required in ["formatting", "compiler", "warnings", "untouched-bytes"] {
        assert!(
            fixture.gates.iter().any(|gate| gate.gate == required),
            "`{}` must run the `{required}` gate, got {:?}",
            fixture.fixture,
            fixture
                .gates
                .iter()
                .map(|gate| gate.gate.as_str())
                .collect::<Vec<_>>()
        );
    }
}

/// Assert the Polonius-only fixture recorded the expected profile outcomes.
fn assert_bor001_profiles(report: &SpikeReport) {
    let bor001 = report
        .fixtures
        .iter()
        .find(|fixture| fixture.fixture == "bor001-conditional-lookup")
        .expect("the corpus must hold bor001");
    let after_nll = bor001
        .profiles
        .iter()
        .find(|outcome| outcome.profile == "nll" && outcome.side == "after")
        .expect("bor001 must record an after/NLL outcome");
    assert_eq!(
        after_nll.outcome, "rejected",
        "bor001's rewritten source must be rejected by NLL"
    );
    assert_eq!(
        after_nll.codes,
        vec![String::from("E0499")],
        "bor001's NLL rejection must carry exactly E0499"
    );
    let after_polonius = bor001
        .profiles
        .iter()
        .find(|outcome| outcome.profile == "polonius-next" && outcome.side == "after")
        .expect("bor001 must record an after/Polonius outcome");
    assert_eq!(
        after_polonius.outcome, "accepted",
        "Polonius must accept bor001's rewritten source"
    );
}

#[test]
fn the_double_replay_report_is_stable_and_every_gate_passes() {
    let first = run_faithful_pipeline("replay-stability-a");
    let second = run_faithful_pipeline("replay-stability-b");
    assert_faithful_report_passes(&first);
    assert_bor001_profiles(&first);
    assert_report_identity_is_well_formed(&first);
    let rendered = render(&first);
    assert_eq!(
        rendered,
        render(&second),
        "two runs over the same corpus must produce identical report bytes"
    );
    let redacted = redact_volatile_values(&rendered, &first);
    assert!(
        !redacted.contains(&first.toolchain_commit) && !redacted.contains(&first.corpus_digest),
        "the snapshot must not retain the raw toolchain commit or corpus digest"
    );
    insta::assert_snapshot!("double_replay_report", redacted);
}

#[test]
fn the_own002_unified_diff_records_every_expected_change() {
    let loaded = load_fixture(&fixture_root(), "own002-owned-param").expect("own002 must load");
    let after = loaded
        .after
        .as_ref()
        .expect("own002 must have an after tree");
    let diff = unified_diff(&loaded.before, after);
    for required in [
        "--- a/src/lib.rs\n+++ b/src/lib.rs\n",
        "--- a/src/alpha.rs\n+++ b/src/alpha.rs\n",
        "--- a/src/beta.rs\n+++ b/src/beta.rs\n",
        "-fn render_label(label: String) -> usize",
        "+fn render_label(label: &str) -> usize",
        "-    let widths: BTreeMap<usize, usize> = BTreeMap::from([(0usize, \
         render_label(name.clone()))]);",
        "+    let widths: BTreeMap<usize, usize> = BTreeMap::from([(0usize, \
         render_label(&name))]);",
        "-    let first = crate::render_label(item.name.clone());",
        "+    let first = crate::render_label(&item.name);",
    ] {
        assert!(
            diff.contains(required),
            "the diff must contain `{required}`, got:\n{diff}"
        );
    }
    assert!(
        !diff.contains("Cargo.toml"),
        "an unchanged file must not appear in the diff, got:\n{diff}"
    );
    assert!(
        !diff.contains("/home") && !diff.contains("README"),
        "the diff must carry fixture-relative paths only, got:\n{diff}"
    );
    insta::assert_snapshot!("own002_unified_diff", diff);
}
