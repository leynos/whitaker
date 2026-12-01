//! Tests for localized parsing and the shared root flags.

use ortho_config::NoOpLocalizer;
use rstest::rstest;

use super::{Cli, Command, is_common_cluster};

#[test]
fn common_flags_are_accepted_before_and_after_subcommands() {
    let before = Cli::try_parse_localized_from(
        ["whitaker", "-q", "install", "--dry-run"],
        &NoOpLocalizer::new(),
    )
    .expect("quiet before install should parse");
    assert!(before.quiet, "quiet should be stored on the root command");
    let after = Cli::try_parse_localized_from(
        ["whitaker", "install", "-vv", "--dry-run"],
        &NoOpLocalizer::new(),
    )
    .expect("repeated verbosity after install should parse");
    assert_eq!(after.verbosity, 2, "repeated verbosity should be counted");
}

#[test]
fn root_flags_are_applied_to_the_shared_installer_request() {
    let cli = Cli::try_parse_localized_from(
        ["whitaker", "install", "--quiet", "--dry-run"],
        &NoOpLocalizer::new(),
    )
    .expect("install command should parse");
    let Command::Install(parsed) = &cli.command else {
        panic!("command should be install");
    };
    let effective = cli.install_arguments(parsed);
    assert!(
        effective.quiet,
        "shared quiet option should reach installer"
    );
    assert!(
        effective.execution.dry_run,
        "installer option should remain set"
    );
}

#[test]
fn attached_value_options_are_not_classified_as_global_clusters() {
    assert!(is_common_cluster("-vq"));
    assert!(!is_common_cluster("-vj2"));
    assert!(!is_common_cluster("-qj2"));
}

#[test]
fn a_target_directory_is_refused_with_the_reason() {
    let error = Cli::try_parse_localized_from(
        ["whitaker", "check", "--target-dir", "out"],
        &NoOpLocalizer::new(),
    )
    .expect_err("`--target-dir` cannot be honoured");

    assert!(
        error
            .to_string()
            .contains("Dylint injects its own target directory"),
        "the refusal must explain why, got: {error}"
    );
}

#[cfg(unix)]
#[test]
fn invalid_utf8_arguments_remain_parseable_as_os_strings() {
    use std::{ffi::OsString, os::unix::ffi::OsStringExt};

    let invalid = OsString::from_vec(vec![0xff]);
    let parsed = Cli::try_parse_localized_from(
        [
            OsString::from("whitaker"),
            OsString::from("install"),
            invalid,
        ],
        &NoOpLocalizer::new(),
    );
    assert!(
        parsed.is_err(),
        "invalid install argument should be rejected"
    );
}

/// A grouped `-p` or `-F` follows the shared flags to the subcommand.
#[rstest]
#[case::package(&["whitaker", "check", "-vp", "member_a"], Some("member_a"), None)]
#[case::features(&["whitaker", "check", "-vF", "cli"], None, Some("cli"))]
fn a_grouped_short_option_reaches_the_subcommand(
    #[case] argv: &[&str],
    #[case] expected_package: Option<&str>,
    #[case] expected_feature: Option<&str>,
) {
    let cli = Cli::try_parse_localized_from(argv.to_vec(), &NoOpLocalizer::new())
        .expect("the grouped option should parse");
    let Command::Check(check) = cli.command else {
        panic!("the fixed command line must select `check`");
    };

    assert_eq!(
        check.cargo.packages.as_slice().first().map(String::as_str),
        expected_package,
        "the grouped package selector must parse"
    );
    assert_eq!(
        check.cargo.features.as_slice().first().map(String::as_str),
        expected_feature,
        "the grouped feature selector must parse"
    );
    assert_eq!(cli.verbosity, 1, "the shared flag must still be read");
}

/// Cargo's `-r` alias survives a shared short-option group.
///
/// Cargo mixes boolean flags in one short cluster.
///
/// `-vr` is `-v -r` and `-vrv` is `-v -r -v`, so Whitaker reads every shared
/// flag wherever it appears before a value and leaves `-r` for clap rather
/// than rejecting the group or dropping a later `v`.
#[rstest]
#[case::release("-vr", 1)]
#[case::release_then_verbose("-vrv", 2)]
#[case::release_first("-rv", 1)]
#[case::double_verbose("-rvv", 2)]
fn a_grouped_release_alias_reaches_the_subcommand(#[case] argument: &str, #[case] verbosity: u8) {
    let cli = Cli::try_parse_localized_from(
        ["whitaker", "check", argument].to_vec(),
        &NoOpLocalizer::new(),
    )
    .expect("the grouped release alias should parse");
    let Command::Check(check) = cli.command else {
        panic!("the fixed command line must select `check`");
    };

    assert!(
        check.cargo.release,
        "{argument} must leave `-r` set for release mode"
    );
    assert_eq!(
        cli.verbosity, verbosity,
        "{argument} must read every shared `v`"
    );
}
