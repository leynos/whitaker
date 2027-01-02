//! The determinism gate's own evidence, against real processes.
//!
//! Nondeterminism across processes is exactly what is being detected, so only
//! real processes can exercise it (`AXIOM-PROCESS`). This is the one test
//! binary that spawns a backend 100 times per fixture, and it is the only place
//! the full 100-run gate runs; the BDD conformance scenarios use three.
//!
//! The doubles under test are chosen for what they prove:
//!
//! - `double-replay` agrees, so the gate is not simply always failing;
//! - `double-hash-order` diverges, and with eight keys the chance that 100 runs agree by luck is
//!   negligible;
//! - `double-flaky-rejection` diverges on the rejection path too; and
//! - `double-hanging` and `double-flooding` are inconclusive, never divergent.

#![expect(
    clippy::expect_used,
    reason = "test-binary fixtures construct literal paths and compile-time constants"
)]

use std::path::PathBuf;

use spike_harness::{
    determinism::{BackendRun, Determinism, EVIDENTIAL_RUNS, run_backend_determinism},
    process::{BackendName, run_backend},
};

/// The spike's fixture directory.
fn fixture_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("the CLI package sits two levels below the spike root")
        .join("fixtures")
}

/// The `rewrite-spike` binary Cargo built for these tests.
fn executable() -> camino::Utf8PathBuf {
    camino::Utf8PathBuf::from(env!("CARGO_BIN_EXE_rewrite-spike"))
}

/// A backend name passed to a determinism run.
#[derive(Clone, Copy)]
struct Backend<'a>(&'a str);

/// A fixture name passed to a determinism run.
#[derive(Clone, Copy)]
struct Fixture<'a>(&'a str);

/// A scratch directory name passed to a determinism run.
#[derive(Clone, Copy)]
struct TestName<'a>(&'a str);

/// The run directory for one test's outcome files.
fn run_directory(test: TestName<'_>) -> camino::Utf8PathBuf {
    let base = std::env::var("CARGO_TARGET_DIR")
        .map_or_else(|_| PathBuf::from("target"), PathBuf::from)
        .join("determinism")
        .join(test.0);
    camino::Utf8PathBuf::from_path_buf(base).expect("the run directory must be UTF-8")
}

/// The test-only rejection fixture directory.
fn tests_data_root() -> PathBuf { PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data") }

/// Return the arguments that run one fixture through one backend.
fn arguments_at(root: &std::path::Path, point: &RunPoint<'_>) -> Vec<String> {
    vec![
        String::from("materialize"),
        String::from("--backend"),
        String::from(point.backend.0),
        String::from("--fixture-root"),
        root.to_string_lossy().into_owned(),
        String::from("--fixture"),
        String::from(point.fixture.0),
    ]
}

/// Return the arguments that run one primary fixture through one backend.
fn arguments(point: &RunPoint<'_>) -> Vec<String> { arguments_at(&fixture_root(), point) }

/// Which backend, fixture, and scratch directory one determinism run uses.
struct RunPoint<'a> {
    /// The backend name.
    backend: Backend<'a>,
    /// The fixture name.
    fixture: Fixture<'a>,
    /// The scratch directory name.
    test: TestName<'a>,
}

/// Run the determinism gate for one backend and fixture under `root`.
fn determinism_at(root: &std::path::Path, point: &RunPoint<'_>, runs: usize) -> Determinism {
    let executable = executable();
    let arguments = arguments_at(root, point);
    let outcome_directory = run_directory(point.test);
    run_backend_determinism(
        &BackendRun {
            backend: point.backend.0,
            executable: &executable,
            arguments: &arguments,
            outcome_directory: &outcome_directory,
        },
        runs,
    )
    .expect("the determinism comparison must not fail at the harness level")
}

/// Run the determinism gate for one primary fixture.
fn determinism(point: &RunPoint<'_>, runs: usize) -> Determinism {
    determinism_at(&fixture_root(), point, runs)
}

#[test]
fn a_faithful_backend_agrees_across_100_processes() {
    for fixture in [
        "own001-clone-only-borrow",
        "own002-owned-param",
        "bor001-conditional-lookup",
        "bor002-remove-reinsert",
    ] {
        let result = determinism(
            &RunPoint {
                backend: Backend("double-replay"),
                fixture: Fixture(fixture),
                test: TestName(&format!("replay-{fixture}")),
            },
            EVIDENTIAL_RUNS,
        );
        let bytes = result
            .reference_bytes()
            .unwrap_or_else(|| panic!("`{fixture}` must agree across 100 runs, got {result:?}"));
        assert!(
            !bytes.is_empty(),
            "`{fixture}`'s agreed outcome must be non-empty, or the comparison was between empty \
             files"
        );
        assert!(
            result.is_evidential(EVIDENTIAL_RUNS),
            "`{fixture}`'s agreement must be evidential, got {result:?}"
        );
    }
}

#[test]
fn a_faithful_backend_agrees_across_100_processes_on_the_stale_snippet_rejection() {
    // The rejection path has its own determinism requirement: typed errors and
    // stable diagnostic data must agree across 100 fresh processes too.
    let result = determinism_at(
        &tests_data_root(),
        &RunPoint {
            backend: Backend("double-replay"),
            fixture: Fixture("own001-stale-snippet"),
            test: TestName("replay-stale-snippet"),
        },
        EVIDENTIAL_RUNS,
    );
    let bytes = result.reference_bytes().unwrap_or_else(|| {
        panic!("the stale-snippet rejection must agree across 100 runs, got {result:?}")
    });
    let text = std::str::from_utf8(bytes).expect("the outcome is UTF-8 JSON");
    assert!(
        text.contains("\"kind\": \"rejected\"")
            && text.contains("spike.capture.stale.snippet")
            && text.contains("binding"),
        "the agreed outcome must carry the typed stale-snippet diagnostic, got {text}"
    );
    assert!(
        result.is_evidential(EVIDENTIAL_RUNS),
        "the rejection agreement must be evidential, got {result:?}"
    );
}

#[test]
fn a_hash_ordered_backend_diverges() {
    let result = determinism(
        &RunPoint {
            backend: Backend("double-hash-order"),
            fixture: Fixture("own001-clone-only-borrow"),
            test: TestName("hash-order"),
        },
        EVIDENTIAL_RUNS,
    );
    match result {
        Determinism::Diverged {
            first_run,
            diverging_run,
            distinct_outcomes,
        } => {
            assert_eq!(first_run, 0, "the reference must be the first run");
            assert!(
                diverging_run > 0,
                "a later run must be the one that diverged"
            );
            assert!(
                distinct_outcomes >= 2,
                "a divergence must show at least two outcomes"
            );
        }
        other => panic!("a hash-ordered backend must diverge, got {other:?}"),
    }
}

#[test]
fn a_hash_ordered_backend_is_not_reported_as_inconclusive() {
    // The distinction the gate exists to preserve: divergence is the backend's
    // fault, inconclusiveness is infrastructure's.
    let result = determinism(
        &RunPoint {
            backend: Backend("double-hash-order"),
            fixture: Fixture("own001-clone-only-borrow"),
            test: TestName("hash-order-not-inconclusive"),
        },
        EVIDENTIAL_RUNS,
    );
    assert!(
        result.is_divergence(),
        "hash-order must be a divergence, got {result:?}"
    );
}

#[test]
fn a_flaky_rejection_diverges() {
    let result = determinism_at(
        &tests_data_root(),
        &RunPoint {
            backend: Backend("double-flaky-rejection"),
            fixture: Fixture("own001-stale-snippet"),
            test: TestName("flaky-rejection"),
        },
        EVIDENTIAL_RUNS,
    );
    assert!(
        result.is_divergence(),
        "a backend that blames a different capture per process must diverge, got {result:?}"
    );
}

/// One backend that must be classified as inconclusive, with its expected key.
struct InconclusiveCase {
    /// The failing backend.
    backend: Backend<'static>,
    /// The scratch directory name.
    test: TestName<'static>,
    /// The diagnostic key the infrastructure fault must carry.
    key: &'static str,
    /// Why the key is expected.
    reason: &'static str,
}

#[test]
fn infrastructure_faults_are_inconclusive() {
    // Hangs and floods are typed infrastructure faults, not divergence: the
    // determinism classification must report them as inconclusive.
    for case in [
        InconclusiveCase {
            backend: Backend("double-hanging"),
            test: TestName("hanging"),
            key: "spike.harness.process.deadline",
            reason: "a hang must be a deadline breach",
        },
        InconclusiveCase {
            backend: Backend("double-flooding"),
            test: TestName("flooding"),
            key: "spike.harness.process.cap",
            reason: "a flood must be a typed cap breach",
        },
    ] {
        let result = determinism(
            &RunPoint {
                backend: case.backend,
                fixture: Fixture("own001-clone-only-borrow"),
                test: case.test,
            },
            3,
        );
        match result {
            Determinism::Inconclusive { run, error } => {
                assert_eq!(run, 0, "the first run must be the one that fails");
                assert_eq!(
                    error.diagnostic_key(),
                    case.key,
                    "{}, got {error}",
                    case.reason
                );
            }
            other => panic!("the backend must be inconclusive, got {other:?}"),
        }
    }
}

#[test]
fn a_crashing_backend_does_not_take_the_harness_with_it() {
    let directory = run_directory(TestName("panicking"));
    std::fs::create_dir_all(&directory).expect("the run directory must be creatable");
    let arguments = arguments(&RunPoint {
        backend: Backend("double-panicking"),
        fixture: Fixture("own001-clone-only-borrow"),
        test: TestName("panicking"),
    });
    let outcome_path = directory.join("outcome-0.json");
    let outcome = run_backend(
        BackendName::new("double-panicking"),
        &executable(),
        &arguments,
        &outcome_path,
    )
    .expect("a crashing backend must be reported, not propagated");
    assert!(
        !outcome.succeeded(),
        "a panicking backend must exit non-zero, got {outcome:?}"
    );
    assert!(
        outcome.outcome_bytes.is_none(),
        "a panicking backend must write no outcome"
    );
}

#[test]
fn an_exit_failure_after_writing_an_outcome_is_still_a_fault() {
    // A backend with a post-materialization error writes the right plan and
    // then fails. The exit status must count, or such a backend would pass.
    let directory = run_directory(TestName("exit-failure"));
    std::fs::create_dir_all(&directory).expect("the run directory must be creatable");
    let arguments = arguments(&RunPoint {
        backend: Backend("double-exit-failure"),
        fixture: Fixture("own001-clone-only-borrow"),
        test: TestName("exit-failure"),
    });
    let outcome_path = directory.join("outcome-0.json");
    let outcome = run_backend(
        BackendName::new("double-exit-failure"),
        &executable(),
        &arguments,
        &outcome_path,
    )
    .expect("the harness must report an exit failure");
    assert!(
        !outcome.succeeded(),
        "a non-zero exit must be visible, got {outcome:?}"
    );
    assert!(
        outcome.outcome_bytes.is_some(),
        "the double must write its outcome before exiting 1, got {outcome:?}"
    );
    let classified = determinism(
        &RunPoint {
            backend: Backend("double-exit-failure"),
            fixture: Fixture("own001-clone-only-borrow"),
            test: TestName("exit-failure-classified"),
        },
        3,
    );
    assert!(
        matches!(classified, Determinism::Failed { .. }),
        "a backend that writes and exits 1 must be a determinism failure, got {classified:?}"
    );
}
