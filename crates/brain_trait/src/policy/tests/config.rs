//! Tests for the `[brain_trait]` configuration table.

use pretty_assertions::assert_eq;
use rstest::rstest;

use super::{BrainTraitConfig, DEFAULT_MAX_METHODS_FOR_ADVICE};
use crate::policy::BrainTraitSettings;

/// Parse a `[brain_trait]` table from TOML text.
fn parse(text: &str) -> Result<BrainTraitConfig, toml::de::Error> { toml::from_str(text) }

/// Check the defaults match the shipped thresholds.
#[test]
fn defaults_match_the_shipped_thresholds() {
    let config = BrainTraitConfig::default();
    let expected = BrainTraitConfig {
        methods_warn: 20,
        methods_deny: 30,
        default_cc_warn: 40,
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
        BrainTraitConfig::default().max_methods_for_advice,
        128,
        "the default cap is 128 until a measurement says otherwise"
    );
}

/// Check each known key sets its field.
#[rstest]
#[case::methods_warn("methods_warn = 25", |c: &BrainTraitConfig| c.methods_warn == 25)]
#[case::methods_deny("methods_deny = 40", |c: &BrainTraitConfig| c.methods_deny == 40)]
#[case::default_cc_warn("default_cc_warn = 50", |c: &BrainTraitConfig| {
    c.default_cc_warn == 50
})]
#[case::max_methods_for_advice("max_methods_for_advice = 3", |c: &BrainTraitConfig| {
    c.max_methods_for_advice == 3
})]
#[case::excluded_crates("excluded_crates = [\"a\", \"b\"]", |c: &BrainTraitConfig| {
    c.excluded_crates == vec![String::from("a"), String::from("b")]
})]
#[case::excluded_paths("excluded_paths = [\"app::legacy\"]", |c: &BrainTraitConfig| {
    c.excluded_paths == vec![String::from("app::legacy")]
})]
fn each_key_parses(#[case] text: &str, #[case] holds: fn(&BrainTraitConfig) -> bool) {
    let config = parse(text).expect("a single known key should parse");
    assert!(holds(&config), "`{text}` should set its field");
}

/// Check degenerate thresholds are accepted unvalidated.
#[rstest]
#[case::zero_methods_warn("methods_warn = 0")]
#[case::zero_methods_deny("methods_deny = 0")]
#[case::zero_default_cc_warn("default_cc_warn = 0")]
#[case::warn_above_deny("methods_warn = 40\nmethods_deny = 1")]
fn degenerate_thresholds_are_accepted(#[case] text: &str) {
    assert!(
        parse(text).is_ok(),
        "`{text}` must be accepted; the policy is proved sound for every configuration"
    );
}

/// Check unknown keys are rejected with a diagnostic naming the field.
#[rstest]
#[case::unknown_key("mystery = 1")]
#[case::typo("methods_warnn = 3")]
#[case::brain_type_key("wmc_warn = 40")]
fn unknown_keys_are_rejected(#[case] text: &str) {
    let error = parse(text).expect_err("an unknown key must be rejected");
    assert!(
        error.to_string().contains("unknown field"),
        "the diagnostic should name the unknown field, got: {error}"
    );
}

/// Check invalid value types are rejected.
#[rstest]
#[case::negative_methods_warn("methods_warn = -1")]
#[case::string_methods_deny("methods_deny = \"thirty\"")]
#[case::scalar_excluded_crates("excluded_crates = 1")]
fn invalid_configuration_is_rejected(#[case] text: &str) {
    assert!(
        parse(text).is_err(),
        "`{text}` is not a valid `[brain_trait]` table"
    );
}

/// Check settings carry the thresholds.
#[test]
fn settings_carry_the_thresholds() {
    let settings = BrainTraitConfig::default().into_settings();
    assert_eq!(
        settings.thresholds.methods_warn(),
        20,
        "warn threshold passes through"
    );
    assert_eq!(
        settings.thresholds.methods_deny(),
        30,
        "deny threshold passes through"
    );
    assert_eq!(
        settings.thresholds.default_cc_warn(),
        40,
        "CC threshold passes through"
    );
}

/// Check malformed path exclusions are reported rather than swallowed.
#[test]
fn malformed_excluded_paths_are_reported_not_swallowed() {
    let config = BrainTraitConfig {
        excluded_paths: vec![String::from("app::"), String::from("app::legacy")],
        ..BrainTraitConfig::default()
    };
    let settings: BrainTraitSettings = config.into_settings();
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
    let config = BrainTraitConfig {
        excluded_crates: vec![String::from("legacy")],
        ..BrainTraitConfig::default()
    };
    let settings = config.into_settings();
    assert!(settings.is_excluded_crate("legacy"), "exact crate matches");
    assert!(
        !settings.is_excluded_crate("legacy_utils"),
        "a longer crate name is a different crate"
    );
}
