//! Behaviour-driven coverage for the backend conformance pipeline.
//!
//! These scenarios drive test doubles through the real pipeline and assert
//! what the harness *rejects*. A faithful backend passing proves nothing on
//! its own; the evidence is that every deliberately faulty double is caught,
//! by the gate that should catch it, with a message that names the fault.
//!
//! The scenarios run with a small run count. The 100-process determinism gate
//! runs only in `determinism.rs`, because it is the one test that needs real
//! process boundaries rather than several runs of one process. The compiler
//! stage is driven by the shared fake executor, because the only real-compiler
//! test binary is `fixture_corpus.rs`.

#![expect(
    unused_braces,
    reason = "the rstest `#[fixture]` expansion wraps its body in a block"
)]
#![expect(
    clippy::expect_used,
    reason = "test-binary fixtures construct literal paths and compile-time constants"
)]

use std::cell::RefCell;

use rstest::fixture;
use rstest_bdd_macros::{given, scenario, then, when};
use spike_harness::{
    pipeline::{PipelineInputs, run_pipeline},
    report::SpikeReport,
};

mod support;

use support::{FakeExecutor, executable, fixture_root};

/// The test-only fixture directory, which holds rejection fixtures.
fn tests_data_root() -> camino::Utf8PathBuf {
    camino::Utf8PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data")
}

#[fixture]
fn world() -> ConformanceWorld { ConformanceWorld::default() }

/// The state one conformance scenario accumulates.
#[derive(Default)]
struct ConformanceWorld {
    backend: String,
    fixture: Option<String>,
    report: RefCell<Option<SpikeReport>>,
}

impl ConformanceWorld {
    /// Run the pipeline for the scenario's backend.
    ///
    /// A rejection fixture lives in `tests/data/` so it never joins the shared
    /// corpus the compiler gate reads; every other scenario uses the primary
    /// fixtures.
    fn run(&self) {
        let root = match &self.fixture {
            Some(name) if name.ends_with("-stale-snippet") => tests_data_root(),
            _ => fixture_root(),
        };

        let target = std::env::var("CARGO_TARGET_DIR").map_or_else(
            |_| camino::Utf8PathBuf::from("target"),
            camino::Utf8PathBuf::from,
        );
        let outcome_root = target.join("outcomes-conformance").join(&self.backend);
        let executable = executable();
        let report = run_pipeline(
            &PipelineInputs {
                backend: &self.backend,
                fixture_root: &root,
                runs: 3,
                executable: &executable,
                outcome_root: &outcome_root,
            },
            &mut FakeExecutor,
        )
        .expect("the pipeline must run");
        *self.report.borrow_mut() = Some(report);
    }

    /// Return the report, or panic naming the missing step.
    fn report(&self) -> std::cell::Ref<'_, SpikeReport> {
        let report = self.report.borrow();
        assert!(
            report.is_some(),
            "the pipeline must have run before this step"
        );
        std::cell::Ref::map(report, |held| held.as_ref().expect("checked above"))
    }

    /// Return the one fixture report the scenario names, or the first.
    fn fixture_report(&self) -> spike_harness::report::FixtureReport {
        let report = self.report();
        match &self.fixture {
            None => report
                .fixtures
                .first()
                .cloned()
                .expect("the corpus must hold at least one fixture"),
            Some(name) => report
                .fixtures
                .iter()
                .find(|fixture| &fixture.fixture == name)
                .cloned()
                .unwrap_or_else(|| panic!("the report must hold `{name}`")),
        }
    }
}

#[given("the {backend} backend")]
fn given_backend(world: &mut ConformanceWorld, backend: String) { world.backend = backend; }

#[given("the rejection fixture \"{fixture}\"")]
fn given_rejection_fixture(world: &mut ConformanceWorld, fixture: String) {
    world.fixture = Some(fixture);
}

#[when("the pipeline runs every primary fixture")]
fn when_pipeline_every(world: &mut ConformanceWorld) { world.run(); }

#[when("the pipeline runs that fixture")]
fn when_pipeline_that(world: &mut ConformanceWorld) { world.run(); }

#[when("the pipeline runs fixture \"{fixture}\"")]
fn when_pipeline_named(world: &mut ConformanceWorld, fixture: String) {
    world.fixture = Some(fixture);
    world.run();
}

#[then("every fixture passes every gate")]
fn then_every_fixture_passes(world: &ConformanceWorld) {
    let report = world.report();
    let failures: Vec<String> = report
        .fixtures
        .iter()
        .filter_map(|fixture| {
            fixture
                .first_failure()
                .map(|gate| format!("{}: {} ({})", fixture.fixture, gate.gate, gate.detail))
        })
        .collect();
    assert!(
        failures.is_empty(),
        "a faithful backend must pass every gate, got {failures:?}"
    );
}

#[then("the report records confidence \"{confidence}\" for \"{fixture}\"")]
fn then_confidence(world: &ConformanceWorld, confidence: String, fixture: String) {
    let report = world.report();
    let found = report
        .fixtures
        .iter()
        .find(|fixture_report| fixture_report.fixture == fixture)
        .map(|fixture_report| format!("{:?}", fixture_report.confidence).to_lowercase())
        .map(|name| name.replace("reviewrequired", "review_required"))
        .map(|name| name.replace("locallyreasoned", "locally_reasoned"));
    assert_eq!(
        found.as_deref(),
        Some(confidence.as_str()),
        "the report must carry the manifest's confidence for `{fixture}`"
    );
}

#[then("the fixture passes with diagnostic key \"{key}\" for capture \"{capture}\"")]
fn then_rejection_passes(world: &ConformanceWorld, key: String, capture: String) {
    let fixture = world.fixture_report();
    let gates: Vec<String> = fixture
        .gates
        .iter()
        .map(|gate| format!("{}={} ({})", gate.gate, gate.is_passed(), gate.detail))
        .collect();
    assert!(
        fixture.all_gates_passed(),
        "the fixture must pass, got {gates:?}"
    );
    let matched = fixture.gates.iter().any(|gate| {
        gate.gate == "rejection"
            && gate.detail.contains(&key)
            && gate.detail.contains(&format!("capture `{capture}`"))
    });
    assert!(
        matched,
        "the rejection gate must report `{key}` for capture `{capture}`, got {gates:?}"
    );
}

#[then("the pipeline stopped after comparing outcomes")]
fn then_rejection_stopped(world: &ConformanceWorld) {
    let fixture = world.fixture_report();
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
    assert!(
        fixture.profiles.is_empty(),
        "a rejection fixture must not record compiler profiles"
    );
}

#[then("no rewritten source was produced")]
fn then_no_rewritten(world: &ConformanceWorld) {
    let fixture = world.fixture_report();
    let names: Vec<&str> = fixture
        .gates
        .iter()
        .map(|gate| gate.gate.as_str())
        .collect();
    assert_eq!(
        names,
        ["determinism", "plan", "expected-ranges"],
        "a failed range-set check must stop before application"
    );
    assert!(
        fixture.gates.iter().all(|gate| !matches!(
            gate.gate.as_str(),
            "rewritten" | "untouched-bytes" | "formatting" | "compiler" | "warnings"
        )),
        "a failed range-set check must produce no rewritten-source or compiler gates"
    );
}

#[then("the backend reports that it received exactly the four declared files")]
fn then_source_auditor_files(world: &ConformanceWorld) {
    let fixture = world.fixture_report();
    let detail = fixture.first_failure().map(|gate| gate.detail.clone());
    assert!(
        detail.as_deref().is_some_and(|found| {
            found.contains("Cargo.toml")
                && found.contains("src/alpha.rs")
                && found.contains("src/beta.rs")
                && found.contains("src/lib.rs")
                && !found.contains("README")
        }),
        "the source auditor must name just the declared files, got {detail:?}"
    );
}

#[then("the harness itself exits normally")]
fn then_harness_exits_normally(world: &ConformanceWorld) {
    let report = world.report();
    assert!(
        report.fixtures.iter().any(|fixture| fixture
            .first_failure()
            .is_some_and(|gate| gate.gate == "determinism")),
        "the crashing backend must be reported as a determinism process failure"
    );
}

/// Assert the fixture's first failure detail contains `needle`.
fn assert_first_failure_contains(world: &ConformanceWorld, needle: &str, context: &str) {
    let fixture = world.fixture_report();
    let detail = fixture.first_failure().map(|gate| gate.detail.clone());
    assert!(
        detail
            .as_deref()
            .is_some_and(|found| found.contains(needle)),
        "the fixture must fail {context}, got {detail:?}"
    );
}

#[then("the fixture fails because a plan was produced where a rejection was expected")]
fn then_plan_where_rejection_expected(world: &ConformanceWorld) {
    assert_first_failure_contains(world, "plan was produced", "for producing a plan");
    assert_rejection_gate_ran(world);
}

#[then("the fixture fails because the diagnostic key differs from the manifest")]
fn then_key_differs(world: &ConformanceWorld) {
    let fixture = world.fixture_report();
    let detail = fixture.first_failure().map(|gate| gate.detail.clone());
    assert!(
        detail.as_deref().is_some_and(|found| {
            found.contains("expected `spike.capture.stale.snippet`")
                && found.contains("rejected with `spike.capture.stale.file`")
        }),
        "the diagnostic key must differ from the manifest, got {detail:?}"
    );
}

#[then("the fixture fails because the edit-range set differs from the manifest")]
fn then_range_set_differs(world: &ConformanceWorld) {
    let fixture = world.fixture_report();
    let detail = fixture.first_failure().map(|gate| gate.detail.clone());
    assert!(
        detail.as_deref().is_some_and(|found| {
            found.contains("range set differed")
                && found.contains("src/lib.rs")
                && !found.contains("Cargo.toml")
        }),
        "the range-set failure must name the differing file, got {detail:?}"
    );
}

/// Assert the rejection gate was the one that failed, not a later stage.
fn assert_rejection_gate_ran(world: &ConformanceWorld) {
    let fixture = world.fixture_report();
    let names: Vec<&str> = fixture
        .gates
        .iter()
        .map(|gate| gate.gate.as_str())
        .collect();
    assert_eq!(
        names,
        ["determinism", "rejection"],
        "a rejection mismatch must stop at the rejection gate and record no later gates"
    );
}

#[then("the fixture fails with a shared-start conflict between two edits in one file")]
fn then_shared_start(world: &ConformanceWorld) {
    let fixture = world.fixture_report();
    let detail = fixture.first_failure().map(|gate| gate.detail.clone());
    assert!(
        detail.as_deref().is_some_and(|found| {
            found.contains("share start offset") && found.contains("spike.plan.edit.shared_start")
        }),
        "a shared-start plan must fail with the typed key and the offsets, got {detail:?}"
    );
}

#[then("the fixture fails because the backend process exited abnormally")]
fn then_abnormal_exit(world: &ConformanceWorld) {
    let fixture = world.fixture_report();
    let failure = fixture.first_failure().map(|gate| gate.detail.clone());
    assert!(
        failure.is_some(),
        "a crashing backend must fail the fixture, got {failure:?}"
    );
    let report = world.report();
    // The harness itself must have completed: a crashing backend is reported,
    // not propagated.
    assert!(
        !report.fixtures.is_empty(),
        "the harness must still produce a report for every fixture"
    );
}

#[scenario(path = "tests/features/backend_conformance.feature", index = 0)]
fn scenario_faithful_passes(world: ConformanceWorld) { let _ = world; }

#[scenario(path = "tests/features/backend_conformance.feature", index = 1)]
fn scenario_stale_rejected(world: ConformanceWorld) { let _ = world; }

#[scenario(path = "tests/features/backend_conformance.feature", index = 2)]
fn scenario_stale_blind_rejected(world: ConformanceWorld) { let _ = world; }

#[scenario(path = "tests/features/backend_conformance.feature", index = 3)]
fn scenario_wrong_kind_rejected(world: ConformanceWorld) { let _ = world; }

#[scenario(path = "tests/features/backend_conformance.feature", index = 4)]
fn scenario_widening_rejected(world: ConformanceWorld) { let _ = world; }

#[scenario(path = "tests/features/backend_conformance.feature", index = 5)]
fn scenario_overlap_detected(world: ConformanceWorld) { let _ = world; }

#[scenario(path = "tests/features/backend_conformance.feature", index = 6)]
fn scenario_source_auditor(world: ConformanceWorld) { let _ = world; }

#[scenario(path = "tests/features/backend_conformance.feature", index = 7)]
fn scenario_crash_reported(world: ConformanceWorld) { let _ = world; }
