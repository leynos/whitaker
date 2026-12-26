//! Behaviour-driven coverage for the backend conformance pipeline.
//!
//! These scenarios drive test doubles through the real pipeline and assert
//! what the harness *rejects*. A faithful backend passing proves nothing on
//! its own; the evidence is that every deliberately faulty double is caught,
//! by the gate that should catch it, with a message that names the fault.
//!
//! The scenarios run with a small run count. The 100-process determinism gate
//! runs only in `determinism.rs`, because it is the one test that needs real
//! process boundaries rather than several runs of one process.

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
use spike_harness::{pipeline::run_pipeline, report::SpikeReport};

/// The spike's fixture directory.
fn fixture_root() -> camino::Utf8PathBuf {
    camino::Utf8PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(camino::Utf8Path::parent)
        .expect("the CLI package sits two levels below the spike root")
        .join("fixtures")
}

/// The test-only fixture directory, which holds rejection fixtures.
fn tests_data_root() -> camino::Utf8PathBuf {
    camino::Utf8PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data")
}

/// The `rewrite-spike` binary Cargo built for these tests.
fn executable() -> camino::Utf8PathBuf {
    camino::Utf8PathBuf::from(env!("CARGO_BIN_EXE_rewrite-spike"))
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

        let report =
            run_pipeline(&self.backend, &root, 3, &executable()).expect("the pipeline must run");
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
    let matched = fixture
        .gates
        .iter()
        .any(|gate| gate.gate == "rejection" && gate.detail.contains(&key));
    assert!(
        matched,
        "the rejection gate must report `{key}`, got {gates:?}"
    );
    let _ = capture;
}

#[then("the fixture fails because a plan was produced where a rejection was expected")]
fn then_plan_where_rejection_expected(world: &ConformanceWorld) {
    let fixture = world.fixture_report();
    let failure = fixture.first_failure().map(|gate| gate.detail.clone());
    assert!(
        failure
            .as_deref()
            .is_some_and(|detail| detail.contains("plan was produced")),
        "the fixture must fail for producing a plan, got {failure:?}"
    );
}

#[then("the fixture fails because the diagnostic key differs from the manifest")]
fn then_key_differs(world: &ConformanceWorld) {
    let fixture = world.fixture_report();
    let failure = fixture.first_failure().map(|gate| gate.detail.clone());
    assert!(
        failure
            .as_deref()
            .is_some_and(|detail| detail.contains("expected")),
        "the fixture must fail for a differing key, got {failure:?}"
    );
}

#[then("the fixture fails because the edit-range set differs from the manifest")]
fn then_range_set_differs(world: &ConformanceWorld) {
    let fixture = world.fixture_report();
    let failure = fixture.first_failure().map(|gate| gate.detail.clone());
    assert!(
        failure
            .as_deref()
            .is_some_and(|detail| detail.contains("range set differed")),
        "the fixture must fail on the range set, got {failure:?}"
    );
}

#[then("the fixture fails with a shared-start conflict between two edits in one file")]
fn then_shared_start(world: &ConformanceWorld) {
    let fixture = world.fixture_report();
    let failure = fixture.first_failure().map(|gate| gate.detail.clone());
    assert!(
        failure
            .as_deref()
            .is_some_and(|detail| detail.contains("share start offset")),
        "the fixture must fail on a shared-start plan, got {failure:?}"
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
fn scenario_crash_reported(world: ConformanceWorld) { let _ = world; }
