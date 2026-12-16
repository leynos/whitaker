//! Tests for the `[brain_type]` configuration table.

use pretty_assertions::assert_eq;
use rstest::rstest;

use super::{BrainTypeConfig, DEFAULT_MAX_METHODS_FOR_ADVICE};
use crate::policy::BrainTypeSettings;

/// Parse a `[brain_type]` table from TOML text.
fn parse(text: &str) -> Result<BrainTypeConfig, toml::de::Error> { toml::from_str(text) }

/// Check the defaults match the shipped thresholds.
#[test]
fn defaults_match_the_shipped_thresholds() {
    let config = BrainTypeConfig::default();
    let expected = BrainTypeConfig {
        wmc_warn: 60,
        wmc_deny: 100,
        lcom4_warn: 2,
        lcom4_deny: 3,
        brain_method_deny_count: 2,
        brain_method_min_cc: 25,
        brain_method_min_lines: 80,
        max_methods_for_advice: DEFAULT_MAX_METHODS_FOR_ADVICE,
        excluded_crates: Vec::new(),
        excluded_paths: Vec::new(),
    };
    assert_eq!(config, expected, "the defaults are the shipped ones");
}

/// Check the default advice cap is 128.
#[test]
fn default_advice_cap_is_128() {
    assert_eq!(
        BrainTypeConfig::default().max_methods_for_advice,
        128,
        "D-8 fixes the default cap at 128 until the EP-M2 measurement says otherwise"
    );
}

/// Check each known key sets its field.
#[rstest]
#[case::wmc_warn("wmc_warn = 50", |c: &BrainTypeConfig| c.wmc_warn == 50)]
#[case::wmc_deny("wmc_deny = 50", |c: &BrainTypeConfig| c.wmc_deny == 50)]
#[case::lcom4_warn("lcom4_warn = 1", |c: &BrainTypeConfig| c.lcom4_warn == 1)]
#[case::lcom4_deny("lcom4_deny = 9", |c: &BrainTypeConfig| c.lcom4_deny == 9)]
#[case::brain_method_deny_count("brain_method_deny_count = 4", |c: &BrainTypeConfig| {
    c.brain_method_deny_count == 4
})]
#[case::brain_method_min_cc("brain_method_min_cc = 4", |c: &BrainTypeConfig| {
    c.brain_method_min_cc == 4
})]
#[case::brain_method_min_lines("brain_method_min_lines = 6", |c: &BrainTypeConfig| {
    c.brain_method_min_lines == 6
})]
#[case::max_methods_for_advice("max_methods_for_advice = 3", |c: &BrainTypeConfig| {
    c.max_methods_for_advice == 3
})]
#[case::excluded_crates("excluded_crates = [\"a\", \"b\"]", |c: &BrainTypeConfig| {
    c.excluded_crates == vec![String::from("a"), String::from("b")]
})]
#[case::excluded_paths("excluded_paths = [\"app::legacy\"]", |c: &BrainTypeConfig| {
    c.excluded_paths == vec![String::from("app::legacy")]
})]
fn each_key_parses(#[case] text: &str, #[case] holds: fn(&BrainTypeConfig) -> bool) {
    let config = parse(text).expect("a single known key should parse");
    assert!(holds(&config), "`{text}` should set its field");
}

/// Check degenerate thresholds are accepted unvalidated.
#[rstest]
#[case::zero_wmc("wmc_warn = 0")]
#[case::warn_above_deny("wmc_warn = 200\nwmc_deny = 1")]
fn degenerate_thresholds_are_accepted(#[case] text: &str) {
    assert!(
        parse(text).is_ok(),
        "`{text}` must be accepted; the policy is proved sound for every configuration"
    );
}

/// Check unknown keys are rejected with a diagnostic naming the field.
#[rstest]
#[case::unknown_key("mystery = 1")]
#[case::foreign_types_warn("foreign_types_warn = 3")]
#[case::typo("wmc_warnn = 3")]
fn unknown_keys_are_rejected(#[case] text: &str) {
    let error = parse(text).expect_err("an unknown key must be rejected");
    assert!(
        error.to_string().contains("unknown field"),
        "the diagnostic should name the unknown field, got: {error}"
    );
}

/// Check settings carry the thresholds and brain-method bounds.
#[test]
fn settings_carry_the_thresholds_and_brain_method_bounds() {
    let settings = BrainTypeConfig::default().into_settings();
    assert_eq!(
        settings.thresholds.wmc_warn(),
        60,
        "warn threshold passes through"
    );
    assert_eq!(
        settings.thresholds.lcom4_deny(),
        3,
        "deny threshold passes through"
    );
    assert_eq!(
        settings.thresholds.brain_method_deny_count(),
        2,
        "deny count passes through"
    );
    assert_eq!(settings.brain_method_min_cc, 25, "brain CC threshold");
    assert_eq!(settings.brain_method_min_lines, 80, "brain LOC threshold");
}

/// Check malformed path exclusions are reported rather than swallowed.
#[test]
fn malformed_excluded_paths_are_reported_not_swallowed() {
    let config = BrainTypeConfig {
        excluded_paths: vec![String::from("app::"), String::from("app::legacy")],
        ..BrainTypeConfig::default()
    };
    let settings: BrainTypeSettings = config.into_settings();
    assert_eq!(
        settings.exclusions.rejected,
        vec![String::from("app::")],
        "the malformed entry must be surfaced to the driver"
    );
    assert!(
        settings.is_excluded_path(&whitaker_common::SimplePath::parse("app::legacy::Store")),
        "the well-formed entry must still take effect"
    );
}

/// Check excluded crate names match exactly.
#[test]
fn excluded_crates_match_exactly() {
    let config = BrainTypeConfig {
        excluded_crates: vec![String::from("legacy")],
        ..BrainTypeConfig::default()
    };
    let settings = config.into_settings();
    assert!(settings.is_excluded_crate("legacy"), "exact crate matches");
    assert!(
        !settings.is_excluded_crate("legacy_utils"),
        "a longer crate name is a different crate"
    );
}
