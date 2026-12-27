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

/// The run directory for one test's outcome files.
fn run_directory(test: &str) -> camino::Utf8PathBuf {
    let base = std::env::var("CARGO_TARGET_DIR")
        .map_or_else(|_| PathBuf::from("target"), PathBuf::from)
        .join("determinism")
        .join(test);
    camino::Utf8PathBuf::from_path_buf(base).expect("the run directory must be UTF-8")
}

/// Return the arguments that run one fixture through one backend.
fn arguments(backend: &str, fixture: &str) -> Vec<String> {
    vec![
        String::from("materialize"),
        String::from("--backend"),
        String::from(backend),
        String::from("--fixture-root"),
        fixture_root().to_string_lossy().into_owned(),
        String::from("--fixture"),
        String::from(fixture),
    ]
}

/// Run the determinism gate for one backend and fixture.
fn determinism(backend: &str, fixture: &str, runs: usize, test: &str) -> Determinism {
    let executable = executable();
    let arguments = arguments(backend, fixture);
    let outcome_directory = run_directory(test);
    run_backend_determinism(
        &BackendRun {
            backend,
            executable: &executable,
            arguments: &arguments,
            outcome_directory: &outcome_directory,
        },
        runs,
    )
    .expect("the determinism comparison must not fail at the harness level")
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
            "double-replay",
            fixture,
            EVIDENTIAL_RUNS,
            &format!("replay-{fixture}"),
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
fn a_hash_ordered_backend_diverges() {
    let result = determinism(
        "double-hash-order",
        "own001-clone-only-borrow",
        EVIDENTIAL_RUNS,
        "hash-order",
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
        "double-hash-order",
        "own001-clone-only-borrow",
        EVIDENTIAL_RUNS,
        "hash-order-not-inconclusive",
    );
    assert!(
        result.is_divergence(),
        "hash-order must be a divergence, got {result:?}"
    );
}

#[test]
fn a_flaky_rejection_diverges() {
    let result = determinism(
        "double-flaky-rejection",
        "own001-clone-only-borrow",
        EVIDENTIAL_RUNS,
        "flaky-rejection",
    );
    assert!(
        result.is_divergence(),
        "a backend that blames a different capture per process must diverge, got {result:?}"
    );
}

#[test]
fn a_hanging_backend_is_inconclusive() {
    let directory = run_directory("hanging");
    std::fs::create_dir_all(&directory).expect("the run directory must be creatable");
    let arguments = arguments("double-hanging", "own001-clone-only-borrow");
    let outcome_path = directory.join("outcome-0.json");
    let error = run_backend(
        BackendName::new("double-hanging"),
        &executable(),
        &arguments,
        &outcome_path,
    )
    .expect_err("a hanging backend must hit the deadline");
    assert_eq!(
        error.diagnostic_key(),
        "spike.harness.process.deadline",
        "a hang must be a deadline breach, got {error}"
    );
}

#[test]
fn a_flooding_backend_is_inconclusive() {
    let directory = run_directory("flooding");
    std::fs::create_dir_all(&directory).expect("the run directory must be creatable");
    let arguments = arguments("double-flooding", "own001-clone-only-borrow");
    let outcome_path = directory.join("outcome-0.json");
    let outcome = run_backend(
        BackendName::new("double-flooding"),
        &executable(),
        &arguments,
        &outcome_path,
    );
    // A flood is a typed cap breach, not a truncated read: the runner reports
    // it as an infrastructure fault rather than silently keeping 64 KiB.
    match outcome {
        Err(error) => assert_eq!(
            error.diagnostic_key(),
            "spike.harness.process.cap",
            "a flood must be a typed cap breach, got {error}"
        ),
        Ok(flooded) => panic!("a flooding backend must breach the cap, got {flooded:?}"),
    }
}

#[test]
fn a_crashing_backend_does_not_take_the_harness_with_it() {
    let directory = run_directory("panicking");
    std::fs::create_dir_all(&directory).expect("the run directory must be creatable");
    let arguments = arguments("double-panicking", "own001-clone-only-borrow");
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
    let directory = run_directory("exit-failure");
    std::fs::create_dir_all(&directory).expect("the run directory must be creatable");
    let arguments = arguments("double-exit-failure", "own001-clone-only-borrow");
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
}
