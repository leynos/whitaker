//! UI harness for the `single_binding_paragraph` lint.
//!
//! The bootstrap example and trybuild fixture keep the current
//! diagnostic-silent contract: the crate may observe function bodies, but it
//! must not report anything until the backward slice and diagnostics land.
#![cfg(feature = "dylint-driver")]
#![cfg_attr(feature = "dylint-driver", feature(rustc_private))]

#[cfg(feature = "dylint-driver")]
extern crate rustc_driver;

use dylint_testing::ui::Test;
use whitaker_common::test_support::run_test_runner;
use whitaker_lint_core::testing::ui::run_with_runner;

#[test]
fn example_compiles_without_diagnostics() {
    let crate_name = env!("CARGO_PKG_NAME");
    run_with_runner(crate_name, "examples", |runner_crate, _| {
        run_test_runner("bootstrap_zero_diagnostic", || {
            let mut test = Test::example(runner_crate, "bootstrap_zero_diagnostic");
            test.rustc_flags(["--test"]);
            test.run();
        })
    })
    .unwrap_or_else(|error| panic!("UI tests should execute without diffs: {error}"));
}

#[test]
fn trybuild_cases_compile_without_diagnostics() {
    let cases = trybuild::TestCases::new();
    cases.pass("tests/ui/bootstrap_zero_diagnostic.rs");
}
