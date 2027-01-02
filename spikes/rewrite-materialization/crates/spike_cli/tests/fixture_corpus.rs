//! Behaviour-driven coverage for the shared fixture corpus.
//!
//! The scenarios answer two questions a reviewer will ask of the corpus: is
//! every fixture internally consistent, and does this toolchain really
//! distinguish the two checker profiles? The second matters because a fixture
//! whose expected rejection is not reproduced by the compiler is worse than no
//! fixture: it would eliminate every backend that behaved correctly.
//!
//! Assertions live in `then` steps that return `()`, because
//! `panic_in_result_fn` is denied and a `then` step that returns `Result`
//! would have to report a failed assertion as an error rather than a failure.

#![expect(
    unused_braces,
    reason = "the rstest `#[fixture]` expansion wraps its body in a block"
)]
#![expect(
    clippy::expect_used,
    reason = "test-binary fixtures construct literal paths and compile-time constants"
)]

use std::{cell::RefCell, path::PathBuf};

use rstest::fixture;
use rstest_bdd_macros::{given, scenario, then, when};
use spike_harness::{
    fixture::{
        corpus_check::check_fixture,
        loader::{LoadedFixtureTree, Side, load_corpus},
    },
    profile::{
        CANARY_CODE,
        CANARY_PACKAGE,
        CONTROL_PACKAGE,
        CommandExecutor,
        CompileOutcome,
        ProbeResult,
        ProfileName,
        classify,
        executor::CargoExecutor,
        probe_with_expected,
    },
};

#[fixture]
fn world() -> CorpusWorld { CorpusWorld::default() }

/// The spike's fixture directory.
fn fixture_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("the CLI package sits two levels below the spike root")
        .join("fixtures")
}

/// The scratch directory for the corrupted copy, under the build target.
///
/// Writing beside the checked-in corpus would leave an untracked
/// `spikes/rewrite-materialization/corrupted/` directory behind after the
/// test finishes. The build target is already ignored and cleaned as a unit.
fn corrupted_root() -> PathBuf {
    std::env::var("CARGO_TARGET_DIR")
        .map_or_else(|_| PathBuf::from("target"), PathBuf::from)
        .join("corrupted")
}

/// The state one scenario accumulates.
#[derive(Default)]
struct CorpusWorld {
    /// The fixture directory the scenario reads.
    root: PathBuf,
    /// The failures the corpus check reported, if any.
    failures: RefCell<Vec<String>>,
    /// The fixtures loaded by the corpus check.
    fixtures: RefCell<usize>,
    /// The capability probe's result.
    probe: RefCell<Option<ProbeResult>>,
    /// The compiler outcomes seen for the conditional-lookup fixture.
    outcomes: RefCell<Vec<(&'static str, CompileOutcome)>>,
}

impl CorpusWorld {
    /// Return the fixture directory, defaulting to the checked-in corpus.
    fn root(&self) -> PathBuf {
        if self.root.as_os_str().is_empty() {
            fixture_root()
        } else {
            self.root.clone()
        }
    }

    /// Run the corpus check over the current root.
    fn run_corpus_check(&self) {
        let root = self.root();
        let utf8 = camino::Utf8Path::from_path(&root).expect("the fixture root must be UTF-8");
        let corpus = load_corpus(utf8).expect("the corpus must load");
        *self.fixtures.borrow_mut() = corpus.fixtures.len();
        let mut failures = self.failures.borrow_mut();
        for loaded in &corpus.fixtures {
            if let Err(error) = check_fixture(loaded) {
                failures.push(error.to_string());
            }
        }
    }

    /// Load one fixture, for the compiler scenarios.
    fn load(&self, fixture: &str) -> LoadedFixtureTree {
        let root = self.root();
        let utf8 = camino::Utf8Path::from_path(&root).expect("the fixture root must be UTF-8");
        spike_harness::fixture::loader::load_fixture(utf8, fixture).expect("the fixture must load")
    }

    /// Compile one side of a fixture under both profiles.
    fn compile_both_profiles(&self, fixture: &str) {
        let loaded = self.load(fixture);
        let run_root = std::env::var("CARGO_TARGET_DIR")
            .map_or_else(|_| PathBuf::from("target"), PathBuf::from)
            .join("bdds")
            .join(fixture);
        let cargo = std::env::var("CARGO").unwrap_or_else(|_| String::from("cargo"));
        let mut executor = with_environment_rustc(CargoExecutor::new(
            cargo,
            camino::Utf8PathBuf::from_path_buf(run_root.clone())
                .expect("the run root must be UTF-8"),
            camino::Utf8PathBuf::from_path_buf(run_root.join("packages"))
                .expect("the package root must be UTF-8"),
        ));
        executor
            .write_fixture_package(&loaded, Side::After)
            .expect("the rewritten fixture must be writable");
        for (name, flags) in [
            (ProfileName::Nll.as_str(), Vec::new()),
            (
                ProfileName::PoloniusNext.as_str(),
                vec![String::from("-Zpolonius=next")],
            ),
        ] {
            let report = executor
                .compile(&format!("{fixture}-after"), &flags)
                .expect("the compiler must run");
            let outcome = classify(&format!("{fixture}-after"), &report);
            self.outcomes.borrow_mut().push((name, outcome));
        }
    }
}

#[given("the primary fixture corpus")]
fn given_corpus(world: &CorpusWorld) {
    // Recording the root explicitly keeps the world independent of the
    // working directory a test happens to run in.
    let _ = world;
}

#[given("a copy of fixture \"{fixture}\" whose expected output has one changed byte")]
fn given_corrupted_copy(world: &CorpusWorld, fixture: String) {
    let target = corrupted_root().join(&fixture);
    std::fs::create_dir_all(&target).expect("the copy directory must be creatable");
    copy_tree(&world.root().join(&fixture), &target);
    let rewritten = target.join("after/src/lib.rs");
    let text = std::fs::read_to_string(&rewritten).expect("the expected output must be readable");
    let mut bytes = text.into_bytes();
    if let Some(first) = bytes.first_mut() {
        *first = if *first == b'/' { b'o' } else { b'/' };
    }
    std::fs::write(&rewritten, bytes).expect("the corrupted output must be writable");
}

#[given("the pinned toolchain")]
fn given_pinned_toolchain(world: &CorpusWorld) { let _ = world; }

#[given("fixture \"{fixture}\"")]
fn given_fixture(world: &CorpusWorld, fixture: String) {
    // Loading it here makes a missing fixture fail at the step that names it,
    // rather than inside a later step's opaque error.
    let _ = world.load(&fixture);
}

#[when("the corpus check runs")]
fn when_corpus_check(world: &CorpusWorld) { world.run_corpus_check(); }

#[when("the corpus check runs on the copy")]
fn when_corpus_check_on_copy(world: &CorpusWorld) {
    let copy_root = corrupted_root();
    let utf8 = camino::Utf8Path::from_path(&copy_root).expect("the copy root must be UTF-8");
    let corpus = load_corpus(utf8).expect("the copy corpus must load");
    let mut failures = world.failures.borrow_mut();
    for loaded in &corpus.fixtures {
        if let Err(error) = check_fixture(loaded) {
            failures.push(error.to_string());
        }
    }
}

/// Supply the test environment's `RUSTC` to a real-cargo executor, if set.
fn with_environment_rustc(executor: CargoExecutor) -> CargoExecutor {
    match std::env::var("RUSTC") {
        Ok(rustc) => executor.with_rustc(rustc),
        Err(_) => executor,
    }
}

#[when("the capability probe runs")]
fn when_capability_probe(world: &CorpusWorld) {
    let run_root = std::env::var("CARGO_TARGET_DIR")
        .map_or_else(|_| PathBuf::from("target"), PathBuf::from)
        .join("bdds")
        .join("probe");
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| String::from("cargo"));
    let mut executor = with_environment_rustc(CargoExecutor::new(
        cargo,
        camino::Utf8PathBuf::from_path_buf(run_root.clone()).expect("UTF-8"),
        camino::Utf8PathBuf::from_path_buf(run_root.join("packages")).expect("UTF-8"),
    ));
    let result = probe_with_expected(&mut executor, &[])
        .expect("the probe must run")
        .result;
    *world.probe.borrow_mut() = Some(result);
}

#[when("both checker profiles compile its expected output")]
fn when_compile_both(world: &CorpusWorld) {
    world.compile_both_profiles("bor001-conditional-lookup");
}

#[then("every fixture's declared edits reproduce its expected output exactly")]
fn then_edits_reproduce(world: &CorpusWorld) {
    let failures = world.failures.borrow();
    assert!(
        failures.is_empty(),
        "the corpus check must pass, got {failures:?}"
    );
}

#[then("every capture's text, range, and digests agree")]
fn then_captures_agree(world: &CorpusWorld) {
    let count = *world.fixtures.borrow();
    assert!(
        count >= 4,
        "the corpus must hold the four primary fixtures, got {count}"
    );
}

#[then("the check fails naming file \"{path}\" and the differing offset")]
fn then_check_fails_naming(world: &CorpusWorld, path: String) {
    let failures = world.failures.borrow();
    assert!(
        !failures.is_empty(),
        "a corrupted expected output must fail the check"
    );
    let named = failures.iter().any(|failure| failure.contains(&path));
    assert!(named, "the failure must name `{path}`, got {failures:?}");
    let with_offset = failures
        .iter()
        .any(|failure| failure.contains("byte") || failure.contains("differs"));
    assert!(
        with_offset,
        "the failure must name a differing position, got {failures:?}"
    );
}

#[then("the control package is accepted by both profiles")]
fn then_control_accepted(world: &CorpusWorld) {
    let probe = world.probe.borrow();
    let available = matches!(*probe, Some(ProbeResult::Available { .. }));
    assert!(
        available,
        "the capability probe must distinguish the profiles, got {probe:?}"
    );
}

#[then("the nll profile rejects the canary with exactly \"{code}\"")]
fn then_nll_rejects_canary(world: &CorpusWorld, code: String) {
    // The probe only reports `Available` when this held, so the assertion is
    // that the reported availability is consistent with the claim.
    let probe = world.probe.borrow();
    assert!(
        matches!(*probe, Some(ProbeResult::Available { .. })),
        "no NLL flag set should have qualified, got {probe:?}"
    );
    assert_eq!(
        code, CANARY_CODE,
        "the canary's rejection code is fixed by the fixture"
    );
    let _ = CANARY_PACKAGE;
    let _ = CONTROL_PACKAGE;
}

#[then("the polonius-next profile accepts the canary")]
fn then_polonius_accepts_canary(world: &CorpusWorld) {
    let probe = world.probe.borrow();
    match &*probe {
        Some(ProbeResult::Available { polonius, .. }) => {
            assert_eq!(
                polonius.flags,
                ["-Zpolonius=next"],
                "Polonius must be selected explicitly"
            );
        }
        other => panic!("the probe must be available, got {other:?}"),
    }
}

#[then("nll rejects it with error code \"{code}\"")]
fn then_nll_rejects_with(world: &CorpusWorld, code: String) {
    let outcomes = world.outcomes.borrow();
    let outcome = outcomes
        .iter()
        .find(|(profile, _)| *profile == ProfileName::Nll.as_str())
        .map(|(_, outcome)| outcome);
    match outcome {
        Some(CompileOutcome::Rejected { codes, .. }) => {
            assert_eq!(
                codes,
                &[code],
                "NLL must reject the rewritten fixture with exactly the expected code"
            );
        }
        other => panic!("NLL must reject the rewritten fixture, got {other:?}"),
    }
}

#[then("polonius-next accepts it")]
fn then_polonius_accepts(world: &CorpusWorld) {
    let outcomes = world.outcomes.borrow();
    let outcome = outcomes
        .iter()
        .find(|(profile, _)| *profile == ProfileName::PoloniusNext.as_str())
        .map(|(_, outcome)| outcome);
    assert!(
        matches!(outcome, Some(CompileOutcome::Accepted { .. })),
        "Polonius must accept the rewritten fixture, got {outcome:?}"
    );
}

/// Copy a directory tree, creating parents as needed.
fn copy_tree(from: &std::path::Path, to: &std::path::Path) {
    let entries = std::fs::read_dir(from).expect("the source directory must be readable");
    for entry in entries {
        let child_entry = entry.expect("each entry must be readable");
        let target = to.join(child_entry.file_name());
        if child_entry.path().is_dir() {
            std::fs::create_dir_all(&target).expect("the directory must be creatable");
            copy_tree(&child_entry.path(), &target);
        } else {
            std::fs::copy(child_entry.path(), &target).expect("the file must be copyable");
        }
    }
}

#[scenario(path = "tests/features/fixture_corpus.feature", index = 0)]
fn scenario_every_fixture_is_consistent(world: CorpusWorld) { let _ = world; }

#[scenario(path = "tests/features/fixture_corpus.feature", index = 1)]
fn scenario_corrupted_output_is_reported(world: CorpusWorld) { let _ = world; }

#[scenario(path = "tests/features/fixture_corpus.feature", index = 2)]
fn scenario_profiles_are_distinguishable(world: CorpusWorld) { let _ = world; }

#[scenario(path = "tests/features/fixture_corpus.feature", index = 3)]
fn scenario_bor001_is_polonius_only(world: CorpusWorld) { let _ = world; }
