//! End-to-end CLI behaviour tests for `whitaker-installer`.
//!
//! These scenarios invoke the installer binary and validate dry-run output,
//! error handling, and (when possible) installation results.
//!
//! The file name is part of the nextest contract: the default profile excludes
//! binaries matching `binary(/^slow_/)` in `.config/nextest.toml`, and
//! `tests/nextest_slow_filter.rs` checks this `nextest-slow` marker against the
//! prefix. Keep both when renaming or splitting this file.

mod prebuilt_markers;
#[path = "slow_cli/scenarios.rs"]
mod scenarios;
#[path = "slow_cli/support.rs"]
mod support;

use std::process::Command;

use rstest_bdd_macros::{given, then, when};
pub(crate) use support::{CliWorld, cli_world};
use support::{
    assert_cli_exits_successfully,
    assert_cli_exits_with_error,
    assert_dry_run_output_is_shown,
    assert_experimental_lint_dry_run_output_is_shown,
    assert_install_warns_about_record,
    assert_installation_succeeds_or_is_skipped,
    assert_no_suite_source_marker,
    assert_pinned_suite_is_named,
    assert_record_written_inside_fixture,
    assert_rejected_suite_ref_is_named,
    assert_source_option_contradiction_is_explained,
    assert_suite_library_is_staged,
    assert_suite_source_marker_names_the_path,
    assert_unknown_lint_message_is_shown,
    configure_dry_run_experimental_lint,
    configure_dry_run_experimental_lint_with_opt_in,
    configure_dry_run_forbidding_source_fallback,
    configure_dry_run_unknown_lint,
    configure_dry_run_with_pinned_suite,
    configure_dry_run_with_target_dir,
    configure_environment_forbidding_source_build_with_build_only,
    configure_forbidden_source_build_with_build_only,
    configure_hostile_suite_ref,
    configure_suite_install,
    configure_suite_install_with_blocked_record,
    is_toolchain_installed,
    pinned_toolchain_channel,
    run_installer_cli,
    workspace_root,
};

#[given("the installer is invoked with dry-run and a target directory")]
fn given_dry_run_with_target_dir(cli_world: &CliWorld) {
    configure_dry_run_with_target_dir(cli_world);
}

#[given("the installer is invoked with dry-run and a pinned suite")]
fn given_dry_run_with_pinned_suite(cli_world: &CliWorld) {
    configure_dry_run_with_pinned_suite(cli_world);
}

#[given("the installer is invoked with a suite reference git would reject")]
fn given_hostile_suite_ref(cli_world: &CliWorld) { configure_hostile_suite_ref(cli_world); }

#[then("the pinned suite is named in the dry-run output")]
fn then_pinned_suite_is_named(cli_world: &CliWorld) { assert_pinned_suite_is_named(cli_world); }

#[given("the installer is invoked with dry-run, no source fallback, and build-only")]
fn given_forbidden_source_build_with_build_only(cli_world: &CliWorld) {
    configure_forbidden_source_build_with_build_only(cli_world);
}

#[given("the installer is invoked with dry-run and no source fallback")]
fn given_dry_run_forbidding_source_fallback(cli_world: &CliWorld) {
    configure_dry_run_forbidding_source_fallback(cli_world);
}

#[given("the installer is invoked with build-only and the environment forbidding a source build")]
fn given_environment_forbids_source_build_with_build_only(cli_world: &CliWorld) {
    configure_environment_forbidding_source_build_with_build_only(cli_world);
}

#[then("the contradiction between the two options is explained")]
fn then_source_option_contradiction_is_explained(cli_world: &CliWorld) {
    assert_source_option_contradiction_is_explained(cli_world);
}

#[then("the suite-source marker names the path taken")]
fn then_suite_source_marker_names_the_path(cli_world: &CliWorld) {
    assert_suite_source_marker_names_the_path(cli_world);
}

#[then("no suite-source marker is written to standard output")]
fn then_no_suite_source_marker(cli_world: &CliWorld) { assert_no_suite_source_marker(cli_world); }

#[then("the rejected suite reference is named")]
fn then_rejected_suite_ref_is_named(cli_world: &CliWorld) {
    assert_rejected_suite_ref_is_named(cli_world);
}

#[given("the installer is invoked with dry-run and an unknown lint")]
fn given_dry_run_unknown_lint(cli_world: &CliWorld) { configure_dry_run_unknown_lint(cli_world); }

#[given("the installer is invoked with dry-run and an experimental lint and no experimental flag")]
fn given_dry_run_experimental_lint(cli_world: &CliWorld) {
    configure_dry_run_experimental_lint(cli_world);
}

#[given(
    "the installer is invoked with dry-run, an experimental lint, and experimental lints enabled"
)]
fn given_dry_run_experimental_lint_with_opt_in(cli_world: &CliWorld) {
    configure_dry_run_experimental_lint_with_opt_in(cli_world);
}

#[given("the installer is invoked to a temporary directory")]
fn given_suite_install(cli_world: &CliWorld) { configure_suite_install(cli_world); }

#[given("the installer is invoked to a temporary directory with an unwritable record")]
fn given_suite_install_with_blocked_record(cli_world: &CliWorld) {
    configure_suite_install_with_blocked_record(cli_world);
}

#[when("the installer CLI is run")]
fn when_installer_cli_run(cli_world: &CliWorld) { run_installer_cli(cli_world); }

#[then("the CLI exits successfully")]
fn then_cli_exits_successfully(cli_world: &CliWorld) { assert_cli_exits_successfully(cli_world); }

#[then("dry-run output is shown")]
fn then_dry_run_output_is_shown(cli_world: &CliWorld) { assert_dry_run_output_is_shown(cli_world); }

#[then("the CLI exits with an error")]
fn then_cli_exits_with_error(cli_world: &CliWorld) { assert_cli_exits_with_error(cli_world); }

#[then("an unknown lint message is shown")]
fn then_unknown_lint_message_is_shown(cli_world: &CliWorld) {
    assert_unknown_lint_message_is_shown(cli_world);
}

#[then("experimental lint dry-run output is shown")]
fn then_experimental_lint_dry_run_output_is_shown(cli_world: &CliWorld) {
    assert_experimental_lint_dry_run_output_is_shown(cli_world);
}

#[then("installation succeeds or is skipped")]
fn then_installation_succeeds_or_is_skipped(cli_world: &CliWorld) {
    assert_installation_succeeds_or_is_skipped(cli_world);
}

#[then("the suite library is staged")]
fn then_suite_library_is_staged(cli_world: &CliWorld) { assert_suite_library_is_staged(cli_world); }

#[then("the installation record is written inside the fixture")]
fn then_record_written_inside_fixture(cli_world: &CliWorld) {
    assert_record_written_inside_fixture(cli_world);
}

#[then("installation succeeds with a warning about the installation record")]
fn then_install_warns_about_record(cli_world: &CliWorld) {
    assert_install_warns_about_record(cli_world);
}

#[test]
fn dry_run_reports_verbosity_levels() {
    let channel = pinned_toolchain_channel();
    if !is_toolchain_installed(&channel) {
        return;
    }

    let run_dry_run = |extra_args: &[&str]| -> String {
        let mut args = vec!["--dry-run", "--toolchain", channel.as_str()];
        args.extend_from_slice(extra_args);

        let output = Command::new(env!("CARGO_BIN_EXE_whitaker-installer"))
            .args(args)
            .current_dir(workspace_root())
            .output()
            .expect("failed to run whitaker-installer");

        assert!(
            output.status.success(),
            "expected success, stderr: {}",
            String::from_utf8_lossy(&output.stderr)
        );

        String::from_utf8_lossy(&output.stderr).to_string()
    };

    let default_output = run_dry_run(&[]);
    assert!(default_output.contains("Verbosity level: 0"));

    let single_output = run_dry_run(&["-v"]);
    assert!(single_output.contains("Verbosity level: 1"));

    let double_output = run_dry_run(&["-vv"]);
    assert!(double_output.contains("Verbosity level: 2"));
}
