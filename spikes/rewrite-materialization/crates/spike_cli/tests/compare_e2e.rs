//! End-to-end tests for the `rewrite-spike compare` subcommand.
//!
//! The faithful run uses three determinism runs to exercise the process
//! boundary quickly and show that a short run is recorded as `not_evidential`.
//! The divergence run uses the full hundred runs, because with eight
//! hash-ordered edits the chance that a shorter run agrees by luck is not
//! negligible.

#![expect(
    clippy::expect_used,
    reason = "test-binary fixtures construct literal paths and compile-time constants"
)]

use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

use camino::Utf8PathBuf;
use spike_harness::report::SpikeReport;

/// The `rewrite-spike` binary Cargo built for these tests.
const fn binary() -> &'static str { env!("CARGO_BIN_EXE_rewrite-spike") }

/// The one-fixture rejection corpus.
fn fixture_root() -> Utf8PathBuf {
    Utf8PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data")
}

/// A report path under the build target, unique to `name`.
fn report_path(name: &str) -> PathBuf {
    let base = scratch_base();
    let path = base.join(format!("{name}.json"));
    if path.exists() {
        fs::remove_file(&path).expect("a stale report must be removable");
    }
    path
}

/// A scratch directory under the build target, unique to `name`.
fn scratch_directory(name: &str) -> PathBuf {
    let path = scratch_base().join(name);
    if path.exists() {
        fs::remove_dir_all(&path).expect("a stale scratch directory must be removable");
    }
    fs::create_dir_all(&path).expect("the scratch directory must be creatable");
    path
}

/// The base directory for compare end-to-end scratch files.
fn scratch_base() -> PathBuf {
    let base = std::env::var("CARGO_TARGET_DIR")
        .map_or_else(|_| PathBuf::from("target"), PathBuf::from)
        .join("compare-e2e");
    fs::create_dir_all(&base).expect("the scratch directory must be creatable");
    base
}

/// Run `compare` with `arguments` and return its output.
fn run_compare(arguments: &[&str]) -> std::process::Output {
    Command::new(binary())
        .arg("compare")
        .args(arguments)
        .output()
        .expect("the compare process must start")
}

/// Read a report written by `compare`.
fn read_report(path: &Path) -> SpikeReport {
    let text = fs::read_to_string(path).expect("the report must be readable");
    serde_json::from_str(&text).expect("the report must be valid JSON")
}

/// Assert `compare` exited with `code`.
fn assert_exit_code(output: &std::process::Output, code: i32, context: &str) {
    assert_eq!(
        output.status.code(),
        Some(code),
        "{context}; stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn a_faithful_backend_writes_a_passing_report_but_short_runs_are_not_evidential() {
    let report_path = report_path("double-replay");
    let root = fixture_root();
    let output = run_compare(&[
        "--backend",
        "double-replay",
        "--report",
        report_path.to_str().expect("the report path must be UTF-8"),
        "--runs",
        "3",
        "--fixture-root",
        root.as_str(),
    ]);
    assert_exit_code(
        &output,
        1,
        "three runs are not evidential, so compare must not succeed",
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("not evidential: 3 determinism runs, exactly 100 required"),
        "compare must explain why a passing report is ineligible, got: {stderr}"
    );
    let report = read_report(&report_path);
    assert!(
        report.all_gates_passed(),
        "the faithful backend must pass every gate: {:?}",
        report.first_failure()
    );
    assert!(
        !report.is_eligible(),
        "a short run must never make the report eligible"
    );
    assert_eq!(
        report.fixtures.len(),
        1,
        "the one-fixture corpus must produce one fixture report"
    );
    let fixture = report
        .fixtures
        .first()
        .expect("the report must hold its one fixture");
    assert_eq!(
        fixture.fixture, "own001-stale-snippet",
        "the report must name the rejection fixture"
    );
    let names: Vec<&str> = fixture
        .gates
        .iter()
        .map(|gate| gate.gate.as_str())
        .collect();
    assert_eq!(
        names,
        ["determinism", "rejection"],
        "a rejection fixture must stop after the rejection gate"
    );
}

#[test]
fn a_hash_ordered_backend_records_divergence_in_the_report() {
    let report_path = report_path("double-hash-order");
    let root = fixture_root();
    let output = run_compare(&[
        "--backend",
        "double-hash-order",
        "--report",
        report_path.to_str().expect("the report path must be UTF-8"),
        "--runs",
        "100",
        "--fixture-root",
        root.as_str(),
    ]);
    assert_exit_code(&output, 1, "a diverging backend must fail the comparison");
    let report = read_report(&report_path);
    assert!(
        !report.all_gates_passed(),
        "a diverging backend must fail the determinism gate"
    );
    let fixture = report
        .fixtures
        .first()
        .expect("the report must hold its one fixture");
    let failure = fixture
        .first_failure()
        .expect("the report must record the first failure");
    assert_eq!(
        failure.gate, "determinism",
        "the divergence must be recorded on the determinism gate, got {failure:?}"
    );
    assert!(
        failure.detail.contains("differed from run 0"),
        "the determinism failure must name the diverging run, got: {}",
        failure.detail
    );
}

#[test]
fn an_unknown_backend_exits_two_and_names_the_backend() {
    let report_path = report_path("missing-backend");
    let output = run_compare(&[
        "--backend",
        "missing",
        "--report",
        report_path.to_str().expect("the report path must be UTF-8"),
        "--runs",
        "3",
    ]);
    assert_exit_code(&output, 2, "an unknown backend is a usage error");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("no backend named missing is registered"),
        "the error must name the missing backend without backticks, got: {stderr}"
    );
    assert!(
        !report_path.exists(),
        "an unknown backend must not write a report"
    );
}

#[test]
fn the_backends_subcommand_lists_every_registered_backend() {
    let output = Command::new(binary())
        .arg("backends")
        .output()
        .expect("the backends process must start");
    assert_exit_code(&output, 0, "listing the registered backends must succeed");
    let stdout = String::from_utf8_lossy(&output.stdout);
    let names: Vec<&str> = stdout.lines().collect();
    let mut expected: Vec<&str> = spike_test_backends::all()
        .iter()
        .map(|backend| spike_contract::SpikeBackend::name(&**backend))
        .collect();
    expected.sort_unstable();
    assert_eq!(
        names, expected,
        "the `backends` subcommand must print every registered backend name, one per line"
    );
}

#[test]
fn an_empty_corpus_is_refused_before_a_backend_runs() {
    let root = scratch_directory("empty-corpus");
    let report_path = report_path("empty-corpus-report");
    let output = run_compare(&[
        "--backend",
        "double-replay",
        "--report",
        report_path.to_str().expect("the report path must be UTF-8"),
        "--runs",
        "100",
        "--fixture-root",
        root.to_str().expect("the corpus path must be UTF-8"),
    ]);
    assert_exit_code(&output, 2, "an empty corpus must be refused");
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("no fixture directories"),
        "the error must say the corpus is empty, got: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        !report_path.exists(),
        "an empty corpus must not write a report"
    );
}
