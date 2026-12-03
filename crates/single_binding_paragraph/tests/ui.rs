//! UI harness for the `single_binding_paragraph` lint.
//!
//! The bootstrap example and trybuild fixture keep the current
//! diagnostic-silent contract: the crate may observe function bodies, but it
//! must not report anything until the backward slice and diagnostics land. The
//! model snapshot pins the facts the adapter computes over real rustc output.
#![cfg(feature = "dylint-driver")]
#![cfg_attr(feature = "dylint-driver", feature(rustc_private))]

#[cfg(feature = "dylint-driver")]
extern crate rustc_driver;

use dylint_testing::ui::Test;
use whitaker_common::test_support::{ChildRole, child_test_path, run_in_child, run_test_runner};
use whitaker_lint_core::testing::ui::run_with_runner;

#[path = "ui/summary_file.rs"]
mod summary_file;

/// Internal test-only hook mirrored in the lint driver.
const STMT_IO_SUMMARY_ENV: &str = "WHITAKER_SINGLE_BINDING_PARAGRAPH_STMT_IO_SUMMARY";

/// Compiles and runs one example, panicking with harness context on failure.
fn run_example(example: &str) {
    let crate_name = env!("CARGO_PKG_NAME");
    let outcome = run_with_runner(crate_name, "examples", |runner_crate, _| {
        run_test_runner(example, || {
            let mut test = Test::example(runner_crate, example);
            test.rustc_flags(["--test"]);
            test.run();
        })
    });
    if let Err(error) = outcome {
        panic!("UI tests should execute without diffs: {error}");
    }
}

/// Runs `example` with the statement-I/O variable pointed at a fresh path,
/// returning the appended summary text.
///
/// The lint driver reads the variable from its process environment, so the run
/// happens in a child process that re-runs `test_fn` with the variable set at
/// spawn time. The parent reads the summary after the child exits and removes
/// the file. Returns `None` in the child, which has nothing further to check.
///
/// The summary lives in an owned temporary directory. A path built from the
/// PID alone can collide after PID reuse, and the writer appends rather than
/// truncates, so the snapshot would then receive two summaries.
fn collect_statement_io_summary(test_fn: &str, example: &str) -> Option<String> {
    let scratch = match tempfile::tempdir() {
        Ok(scratch) => scratch,
        Err(error) => panic!("a scratch directory should be created: {error}"),
    };
    let summary_path = scratch.path().join("summary.txt");
    let Some(summary_value) = summary_path.to_str() else {
        panic!("the summary path should be valid UTF-8");
    };
    let test_path = child_test_path(module_path!(), test_fn);
    let role = match run_in_child(
        &test_path,
        &[(STMT_IO_SUMMARY_ENV, Some(summary_value))],
        || run_example(example),
    ) {
        Ok(role) => role,
        Err(error) => panic!("the summary child test should pass: {error}"),
    };
    if role == ChildRole::Child {
        return None;
    }
    Some(summary_file::take_summary(&summary_path))
}

/// Verifies that the example compiles without diagnostics.
#[test]
fn example_compiles_without_diagnostics() { run_example("bootstrap_zero_diagnostic"); }

/// Verifies that the example harness records statement I/O.
#[test]
fn example_harness_records_statement_io() {
    let Some(summary) =
        collect_statement_io_summary("example_harness_records_statement_io", "stmt_io_model")
    else {
        return;
    };

    // The kill switch is observable only as an absence: the allowed body's
    // binding never reaches the summary, while every other body is lowered.
    assert!(
        !summary.contains("doubled"),
        "an allowed body must contribute nothing, got:\n{summary}"
    );
    insta::assert_snapshot!(summary);
}

/// Verifies that the trybuild cases compile without diagnostics.
#[test]
fn trybuild_cases_compile_without_diagnostics() {
    let cases = trybuild::TestCases::new();
    cases.pass("tests/ui/bootstrap_zero_diagnostic.rs");
    cases.pass("tests/ui/stmt_io_model.rs");
}
