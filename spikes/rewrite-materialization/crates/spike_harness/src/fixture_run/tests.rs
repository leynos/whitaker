//! Unit tests for the fixture run, driven through a fake command executor.

use camino::Utf8Path;
use spike_contract::SourceMap;

use super::*;
use crate::{
    profile::{CargoMessage, CompileReport, FormatReport},
    spike_error::HarnessError,
};

/// A fake executor that returns canned compile reports by package name and
/// records every call.
#[derive(Default)]
struct FakeExecutor {
    /// The commit `rustc -vV` reports.
    commit: Option<String>,
    /// The reports keyed by package name and flags; the last match wins.
    answers: Vec<(String, Vec<String>, CompileReport)>,
    /// Every compile call made, as `(package, flags)`.
    calls: Vec<(String, Vec<String>)>,
}

impl FakeExecutor {
    /// Return an executor with the pinned commit and the standard probe
    /// answers.
    fn pinned() -> Self {
        let commit = Some(String::from("57d06900fd7d9ee06d3a7f323bb77f17ab3cfaf8"));
        let mut executor = Self {
            commit,
            answers: Vec::new(),
            calls: Vec::new(),
        };
        executor.answer(CONTROL_PACKAGE, &[], accepted(CONTROL_PACKAGE));
        executor.answer(CANARY_PACKAGE, &[], rejected(CANARY_PACKAGE, CANARY_CODE));
        executor.answer(
            CANARY_PACKAGE,
            &[String::from("-Zpolonius=next")],
            accepted(CANARY_PACKAGE),
        );
        executor
    }

    /// Add a canned report for `package` under `flags`.
    fn answer(&mut self, package: &str, flags: &[String], report: CompileReport) {
        self.answers
            .push((String::from(package), flags.to_vec(), report));
    }

    /// Answer a fixture package's two profiles.
    fn answer_fixture(&mut self, package: &str, nll: CompileReport, polonius: CompileReport) {
        self.answer(package, &[], nll);
        self.answer(package, &[String::from("-Zpolonius=next")], polonius);
    }

    /// Return the number of calls made for a package prefix.
    fn calls_for(&self, prefix: &str) -> usize {
        self.calls
            .iter()
            .filter(|(package, _)| package.starts_with(prefix))
            .count()
    }
}

impl CommandExecutor for FakeExecutor {
    fn compile(&mut self, package: &str, flags: &[String]) -> Result<CompileReport, HarnessError> {
        self.calls.push((String::from(package), flags.to_vec()));
        self.answers
            .iter()
            .rev()
            .find(|(name, wanted, _)| name == package && wanted == flags)
            .map(|(_, _, report)| report.clone())
            .ok_or_else(|| HarnessError::Compiler {
                message: format!("no canned answer for {package} with {flags:?}"),
            })
    }

    fn compile_sources(
        &mut self,
        package: &str,
        _sources: &SourceMap,
        flags: &[String],
    ) -> Result<CompileReport, HarnessError> {
        self.compile(package, flags)
    }

    fn check_formatting(
        &mut self,
        package: &str,
        _sources: &SourceMap,
    ) -> Result<FormatReport, HarnessError> {
        Err(HarnessError::Compiler {
            message: format!("unexpected formatting check for {package}"),
        })
    }

    fn compiler_commit(&mut self) -> Result<Option<String>, HarnessError> {
        Ok(self.commit.clone())
    }
}

use crate::profile::{CANARY_CODE, CANARY_PACKAGE, CONTROL_PACKAGE};

/// Build a compile report from its messages and exit status.
fn report(exit_code: i32, messages: Vec<CargoMessage>) -> CompileReport {
    CompileReport {
        messages,
        exit_code: Some(exit_code),
    }
}

/// Return an accepted report.
fn accepted(package: &str) -> CompileReport {
    report(
        0,
        vec![
            CargoMessage::Artefact {
                package: String::from(package),
            },
            CargoMessage::BuildFinished { success: true },
        ],
    )
}

/// Return a rejected report carrying `code`.
fn rejected(_package: &str, code: &str) -> CompileReport {
    report(
        101,
        vec![
            CargoMessage::Diagnostic {
                code: Some(String::from(code)),
                level: String::from("error"),
            },
            CargoMessage::BuildFinished { success: false },
        ],
    )
}

/// Return a report with a warning and a successful finish.
fn accepted_with_warning(package: &str, warning: &str) -> CompileReport {
    report(
        0,
        vec![
            CargoMessage::Diagnostic {
                code: Some(String::from(warning)),
                level: String::from("warning"),
            },
            CargoMessage::Artefact {
                package: String::from(package),
            },
            CargoMessage::BuildFinished { success: true },
        ],
    )
}

/// Add all four primary fixtures' expected answers to `executor`.
fn answer_primary_fixtures(executor: &mut FakeExecutor) {
    let accepted_both = |fake: &mut FakeExecutor, fixture: &str, after_nll: CompileReport| {
        let before = format!("{fixture}-before");
        let after = format!("{fixture}-after");
        let ok = accepted(&before);
        fake.answer_fixture(&before, ok.clone(), ok);
        let after_polonius = accepted(&after);
        fake.answer_fixture(&after, after_nll, after_polonius);
    };
    accepted_both(
        executor,
        "own001-clone-only-borrow",
        accepted("own001-clone-only-borrow-after"),
    );
    accepted_both(
        executor,
        "own002-owned-param",
        accepted("own002-owned-param-after"),
    );
    accepted_both(
        executor,
        "bor001-conditional-lookup",
        rejected("bor001-conditional-lookup-after", "E0499"),
    );
    accepted_both(
        executor,
        "bor002-remove-reinsert",
        accepted("bor002-remove-reinsert-after"),
    );
}

/// The primary fixture directory.
fn corpus_root() -> camino::Utf8PathBuf {
    Utf8Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Utf8Path::parent)
        .expect("the harness package sits two levels below the spike root")
        .join("fixtures")
}

#[test]
fn the_fixture_run_prints_the_exact_plan_table() {
    let mut executor = FakeExecutor::pinned();
    answer_primary_fixtures(&mut executor);
    let run = run(&corpus_root(), &mut executor).expect("the fixtures must run");
    assert!(run.passed, "the faithful compiler answers must pass");
    let expected = concat!(
        "toolchain: rustc commit 57d06900f (matches every fixture manifest)\n",
        "probe: control accepted by both profiles; canary nll=rejected{E0499} ",
        "polonius-next=accepted\n",
        "bor001-conditional-lookup  before nll=accepted polonius-next=accepted | ",
        "after nll=rejected{E0499} polonius-next=accepted\n",
        "bor002-remove-reinsert     before nll=accepted polonius-next=accepted | ",
        "after nll=accepted polonius-next=accepted\n",
        "own001-clone-only-borrow   before nll=accepted polonius-next=accepted | ",
        "after nll=accepted polonius-next=accepted\n",
        "own002-owned-param         before nll=accepted polonius-next=accepted | ",
        "after nll=accepted polonius-next=accepted\n",
        "4 fixtures consistent: declared edits reproduce every expected output byte for byte; ",
        "no new warnings\n",
    );
    assert_eq!(run.text, expected, "the table must match the plan exactly");
    assert_eq!(
        executor.calls_for("own001-clone-only-borrow"),
        4,
        "each fixture side must be compiled once per profile"
    );
}

#[test]
fn a_toolchain_mismatch_makes_both_profiles_unavailable() {
    let mut executor = FakeExecutor::pinned();
    executor.commit = Some(String::from("deadbeef00000000000000000000000000000000"));
    answer_primary_fixtures(&mut executor);
    let run = run(&corpus_root(), &mut executor).expect("the fixtures must run");
    assert!(!run.passed, "a mismatched toolchain must fail the run");
    assert!(
        run.text.contains("does not match every fixture manifest"),
        "the toolchain line must name the mismatch, got:\n{}",
        run.text
    );
    assert!(
        run.text.contains("probe: unavailable"),
        "the probe line must report unavailability, got:\n{}",
        run.text
    );
    assert_eq!(
        executor.calls_for("own001"),
        0,
        "no fixture may compile under a mismatched toolchain"
    );
}

#[test]
fn a_missing_compiler_commit_is_a_failed_toolchain_check() {
    let mut executor = FakeExecutor::pinned();
    executor.commit = None;
    answer_primary_fixtures(&mut executor);
    let run = run(&corpus_root(), &mut executor).expect("the fixtures must run");
    assert!(!run.passed, "a missing commit must fail the run");
    assert!(
        run.text.contains("rustc commit <unknown>"),
        "the toolchain line must name the missing commit, got:\n{}",
        run.text
    );
}

#[test]
fn an_unexpected_compile_outcome_fails_the_run_naming_it() {
    let mut executor = FakeExecutor::pinned();
    answer_primary_fixtures(&mut executor);
    executor.answer_fixture(
        "bor001-conditional-lookup-after",
        accepted("bor001-conditional-lookup-after"),
        accepted("bor001-conditional-lookup-after"),
    );
    let run = run(&corpus_root(), &mut executor).expect("the fixtures must run");
    assert!(!run.passed, "a differing outcome must fail the run");
    assert!(
        run.reason.contains("bor001-conditional-lookup")
            && run.reason.contains("nll")
            && run.reason.contains("rejected{E0499}")
            && run.reason.contains("accepted"),
        "the reason must name the fixture, profile, and outcomes, got: {}",
        run.reason
    );
}

#[test]
fn an_inconclusive_compile_fails_the_run() {
    let mut executor = FakeExecutor::pinned();
    answer_primary_fixtures(&mut executor);
    executor.answer_fixture(
        "own001-clone-only-borrow-after",
        report(101, vec![CargoMessage::BuildFinished { success: false }]),
        accepted("own001-clone-only-borrow-after"),
    );
    let run = run(&corpus_root(), &mut executor).expect("the fixtures must run");
    assert!(!run.passed, "an inconclusive compile must fail the run");
    assert!(
        run.reason.contains("inconclusive"),
        "the reason must say inconclusive, got: {}",
        run.reason
    );
}

#[test]
fn a_new_warning_in_after_fails_the_run() {
    let mut executor = FakeExecutor::pinned();
    answer_primary_fixtures(&mut executor);
    executor.answer_fixture(
        "own002-owned-param-after",
        accepted_with_warning("own002-owned-param-after", "unused_variables"),
        accepted("own002-owned-param-after"),
    );
    let run = run(&corpus_root(), &mut executor).expect("the fixtures must run");
    assert!(!run.passed, "a new warning must fail the run");
    assert!(
        run.reason.contains("unused_variables") && run.reason.contains("nll"),
        "the reason must name the warning and profile, got: {}",
        run.reason
    );
}

#[test]
fn a_warning_already_present_before_is_not_new() {
    let mut executor = FakeExecutor::pinned();
    answer_primary_fixtures(&mut executor);
    executor.answer_fixture(
        "own002-owned-param-before",
        accepted_with_warning("own002-owned-param-before", "unused_variables"),
        accepted("own002-owned-param-before"),
    );
    executor.answer_fixture(
        "own002-owned-param-after",
        accepted_with_warning("own002-owned-param-after", "unused_variables"),
        accepted("own002-owned-param-after"),
    );
    let run = run(&corpus_root(), &mut executor).expect("the fixtures must run");
    assert!(
        run.passed,
        "the same warning before and after is not new, reason: {}",
        run.reason
    );
}

#[test]
fn the_selected_profiles_are_used_for_fixture_compiles() {
    let mut executor = FakeExecutor::pinned();
    answer_primary_fixtures(&mut executor);
    let _run = run(&corpus_root(), &mut executor).expect("the fixtures must run");
    let used_polonius = executor.calls.iter().any(|(package, flags)| {
        package.ends_with("-before") && flags == &[String::from("-Zpolonius=next")]
    });
    let used_nll = executor
        .calls
        .iter()
        .any(|(package, flags)| package.ends_with("-before") && flags.is_empty());
    assert!(
        used_polonius && used_nll,
        "both probed profiles must reach the fixture compiles, got {:?}",
        executor.calls
    );
}
