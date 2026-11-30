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

use std::{
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};

use dylint_testing::ui::Test;
use whitaker_common::test_support::{run_test_runner, with_env_var};
use whitaker_lint_core::testing::ui::run_with_runner;

/// Internal test-only hook mirrored in the lint driver.
const STMT_IO_SUMMARY_ENV: &str = "WHITAKER_SINGLE_BINDING_PARAGRAPH_STMT_IO_SUMMARY";

/// Compiles and runs one example, panicking with harness context on failure.
fn run_example(example: &str) {
    let crate_name = env!("CARGO_PKG_NAME");
    run_with_runner(crate_name, "examples", |runner_crate, _| {
        run_test_runner(example, || {
            let mut test = Test::example(runner_crate, example);
            test.rustc_flags(["--test"]);
            test.run();
        })
    })
    .unwrap_or_else(|error| panic!("UI tests should execute without diffs: {error}"));
}

#[test]
fn example_compiles_without_diagnostics() { run_example("bootstrap_zero_diagnostic"); }

#[test]
fn example_harness_records_statement_io() {
    let summary_path = unique_summary_path();
    with_env_var(STMT_IO_SUMMARY_ENV, summary_path.as_os_str(), || {
        run_example("stmt_io_model");
        let summary = match std::fs::read_to_string(&summary_path) {
            Ok(summary) => summary,
            Err(error) => panic!("statement I/O summary should be written: {error}"),
        };
        let _cleanup = std::fs::remove_file(&summary_path);
        insta::assert_snapshot!(summary);
    });
}

#[test]
fn trybuild_cases_compile_without_diagnostics() {
    let cases = trybuild::TestCases::new();
    cases.pass("tests/ui/bootstrap_zero_diagnostic.rs");
    cases.pass("tests/ui/stmt_io_model.rs");
}

/// Returns a fresh summary path for one test run.
fn unique_summary_path() -> PathBuf {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let suffix = COUNTER.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!("stmt-io-{suffix}-{}.txt", std::process::id()))
}
