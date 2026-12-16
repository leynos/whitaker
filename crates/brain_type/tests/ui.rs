//! UI harness for the `brain_type` lint.
//!
//! Two lanes run inside one `ui` test (D-15): the default lane (`ui/`) and a
//! `--test` lane (`ui-test/`, the only way to exercise the `cfg(test)`
//! exclusion). Running both in sequence means the harness inherits the
//! `serial-dylint-ui` nextest group and its timeout with no new override.
#![cfg_attr(feature = "dylint-driver", feature(rustc_private))]

#[cfg(feature = "dylint-driver")]
extern crate rustc_driver;

use std::path::Path;

use camino::Utf8Path;
use dylint_testing::ui::Test;
use serial_test::serial;
use whitaker_common::test_support::{prepare_fixture, run_fixtures_with, run_test_runner};
use whitaker_lint_core::testing::ui::{HarnessError, child_test_path, run_in_locale_child};

/// One UI lane: its directory and whether its fixtures compile as `--test`.
///
/// The two travel together through every stage of a run, and pairing them
/// keeps the per-fixture helper from taking a separate boolean.
#[derive(Clone, Copy)]
struct Lane<'a> {
    /// Fixture directory, such as `ui` or `ui-test`.
    directory: &'a Utf8Path,
    /// Whether the lane compiles its fixtures as `--test` crates.
    is_test_build: bool,
}

/// Run the default lane, then the `--test` lane.
///
/// Both lanes run in a child process that inherits no `DYLINT_LOCALE`, so an
/// ambient value cannot change the expected diagnostics.
#[test]
#[serial]
fn ui() {
    let test_path = child_test_path(module_path!(), "ui");
    run_in_locale_child(&test_path, None, || {
        run_lane("ui", false).expect("default-lane UI fixtures should match");
        run_lane("ui-test", true).expect("`--test`-lane UI fixtures should match");
    });
}

/// Run one lane under the ambient locale.
fn run_lane(directory: &str, is_test_build: bool) -> Result<(), HarnessError> {
    whitaker_lint_core::testing::ui::run_with_runner(
        env!("CARGO_PKG_NAME"),
        directory,
        move |package, fixtures| {
            run_fixtures_with(package, fixtures, |fixture_package, fixture_dir, source| {
                let lane = Lane {
                    directory: fixture_dir,
                    is_test_build,
                };
                run_fixture(fixture_package, &lane, source)
            })
        },
    )
}

/// Prepare `source` and compare its output, honouring the lane's build mode.
fn run_fixture(crate_name: &str, lane: &Lane<'_>, source: &Path) -> Result<(), String> {
    let fixture_name = source
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or("fixture");

    let mut environment = prepare_fixture(lane.directory, source)
        .map_err(|error| format!("failed to prepare {fixture_name}: {error}"))?;

    let mut test = Test::src_base(crate_name, environment.workdir());
    if let Some(config) = environment.take_config() {
        test.dylint_toml(config);
    }
    // Fixtures are ordinary 2021-edition crates: `async fn` and other modern
    // syntax must compile, and the harness defaults to the 2015 edition.
    test.rustc_flags(["--edition", "2021"]);
    if lane.is_test_build {
        test.rustc_flags(["--test"]);
    }

    run_test_runner(fixture_name, || test.run())
}
