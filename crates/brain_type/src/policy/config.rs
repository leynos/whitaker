//! Configuration for the `brain_type` lint.
//!
//! Settings come from a `[brain_type]` table in `dylint.toml`. The same table
//! is what roadmap item 6.6.1 will map a `whitaker.toml` section onto, so this
//! type is the single configuration schema rather than one of two.
//!
//! Threshold values are accepted unvalidated, including zero and a warn
//! threshold above its deny counterpart. That matches the shipped
//! `BrainTypeThresholdsBuilder` and the `macro_aware_cognitive_complexity`
//! precedent: a caller who configures nonsense gets the policy they asked for,
//! and the gate's soundness proof covers every configuration rather than a
//! validated subset.

use serde::Deserialize;
use whitaker_common::brain_type_metrics::evaluation::{
    BrainTypeThresholds,
    BrainTypeThresholdsBuilder,
};
use whitaker_lint_core::path_exclusion::{PathExclusions, PathExclusionsBuild};

/// Default cognitive-complexity threshold for a brain method.
pub const DEFAULT_BRAIN_METHOD_MIN_CC: usize = 25;

/// Default line-count threshold for a brain method.
pub const DEFAULT_BRAIN_METHOD_MIN_LINES: usize = 80;

/// Default cap on the method count for which decomposition advice is computed.
pub const DEFAULT_MAX_METHODS_FOR_ADVICE: usize = 128;

/// The `[brain_type]` configuration table.
///
/// Unknown keys are rejected so a misspelled threshold fails loudly instead of
/// silently taking its default. `foreign_types_warn` is deliberately absent:
/// foreign reach has no threshold in `evaluate_brain_type`, so a key promising
/// one would be a lie.
///
/// # Examples
///
/// ```
/// use brain_type::policy::BrainTypeConfig;
///
/// let config: BrainTypeConfig = toml::from_str("wmc_warn = 50").expect("valid table");
/// assert_eq!(config.wmc_warn, 50, "the configured warn threshold is read");
/// assert_eq!(config.wmc_deny, 100, "unset keys keep their defaults");
/// ```
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct BrainTypeConfig {
    /// WMC at or above which the warn rule's WMC condition is met.
    pub wmc_warn: usize,
    /// WMC at or above which the deny rule triggers.
    pub wmc_deny: usize,
    /// LCOM4 at or above which the warn rule's cohesion condition is met.
    pub lcom4_warn: usize,
    /// LCOM4 at or above which the deny rule triggers.
    pub lcom4_deny: usize,
    /// Brain method count at or above which the deny rule triggers.
    pub brain_method_deny_count: usize,
    /// Cognitive complexity at or above which a method is a brain method.
    pub brain_method_min_cc: usize,
    /// Line count at or above which a method is a brain method.
    pub brain_method_min_lines: usize,
    /// Cap above which decomposition advice is omitted; zero disables advice.
    pub max_methods_for_advice: usize,
    /// Crate names whose types are never judged.
    pub excluded_crates: Vec<String>,
    /// Crate-anchored paths whose types are never judged.
    pub excluded_paths: Vec<String>,
}

impl Default for BrainTypeConfig {
    /// Return the configuration with the shipped defaults.
    fn default() -> Self {
        Self {
            wmc_warn: 60,
            wmc_deny: 100,
            lcom4_warn: 2,
            lcom4_deny: 3,
            brain_method_deny_count: 2,
            brain_method_min_cc: DEFAULT_BRAIN_METHOD_MIN_CC,
            brain_method_min_lines: DEFAULT_BRAIN_METHOD_MIN_LINES,
            max_methods_for_advice: DEFAULT_MAX_METHODS_FOR_ADVICE,
            excluded_crates: Vec::new(),
            excluded_paths: Vec::new(),
        }
    }
}

impl BrainTypeConfig {
    /// Convert the table into the settings the policy uses.
    ///
    /// Malformed `excluded_paths` entries are reported through the returned
    /// build so the driver can warn about each under the lint's log target.
    ///
    /// # Examples
    ///
    /// ```
    /// use brain_type::policy::BrainTypeConfig;
    ///
    /// let settings = BrainTypeConfig::default().into_settings();
    /// assert_eq!(
    ///     settings.thresholds.wmc_warn(),
    ///     60,
    ///     "the default warn threshold passes through"
    /// );
    /// assert!(
    ///     settings.exclusions.exclusions.is_empty(),
    ///     "default settings exclude no paths"
    /// );
    /// ```
    #[must_use]
    pub fn into_settings(self) -> BrainTypeSettings {
        let thresholds = BrainTypeThresholdsBuilder::new()
            .wmc_warn(self.wmc_warn)
            .wmc_deny(self.wmc_deny)
            .lcom4_warn(self.lcom4_warn)
            .lcom4_deny(self.lcom4_deny)
            .brain_method_deny_count(self.brain_method_deny_count)
            .build();
        let exclusions = PathExclusions::build(&self.excluded_paths);

        BrainTypeSettings {
            thresholds,
            brain_method_min_cc: self.brain_method_min_cc,
            brain_method_min_lines: self.brain_method_min_lines,
            max_methods_for_advice: self.max_methods_for_advice,
            excluded_crates: self.excluded_crates,
            exclusions,
        }
    }
}

/// Resolved settings for one lint run.
///
/// # Examples
///
/// ```
/// use brain_type::policy::BrainTypeConfig;
///
/// let settings = BrainTypeConfig::default().into_settings();
/// assert_eq!(
///     settings.brain_method_min_cc, 25,
///     "the default brain-method complexity is 25"
/// );
/// assert_eq!(
///     settings.brain_method_min_lines, 80,
///     "the default brain-method line count is 80"
/// );
/// assert_eq!(
///     settings.max_methods_for_advice, 128,
///     "the default advice cap is 128"
/// );
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BrainTypeSettings {
    /// Thresholds consumed by the shipped `evaluate_brain_type`.
    pub thresholds: BrainTypeThresholds,
    /// Cognitive complexity at or above which a method is a brain method.
    pub brain_method_min_cc: usize,
    /// Line count at or above which a method is a brain method.
    pub brain_method_min_lines: usize,
    /// Cap above which decomposition advice is omitted; zero disables advice.
    pub max_methods_for_advice: usize,
    /// Crate names whose types are never judged.
    pub excluded_crates: Vec<String>,
    /// Path exclusion set plus the entries rejected while building it.
    pub exclusions: PathExclusionsBuild,
}

impl BrainTypeSettings {
    /// Return `true` when `crate_name` is excluded from the lint.
    ///
    /// # Examples
    ///
    /// ```
    /// use brain_type::policy::{BrainTypeConfig, BrainTypeSettings};
    ///
    /// let config = BrainTypeConfig {
    ///     excluded_crates: vec![String::from("test_utils")],
    ///     ..BrainTypeConfig::default()
    /// };
    /// assert!(
    ///     config.into_settings().is_excluded_crate("test_utils"),
    ///     "the configured crate name is excluded"
    /// );
    /// ```
    #[must_use]
    pub fn is_excluded_crate(&self, crate_name: &str) -> bool {
        self.excluded_crates
            .iter()
            .any(|excluded| excluded == crate_name)
    }

    /// Return `true` when `def_path` falls within a configured path exclusion.
    ///
    /// # Examples
    ///
    /// ```
    /// use brain_type::policy::BrainTypeConfig;
    /// use whitaker_common::SimplePath;
    ///
    /// let config = BrainTypeConfig {
    ///     excluded_paths: vec![String::from("my_app::legacy")],
    ///     ..BrainTypeConfig::default()
    /// };
    /// let settings = config.into_settings();
    /// assert!(
    ///     settings.is_excluded_path(&SimplePath::parse("my_app::legacy::Reader")),
    ///     "a nested item under the excluded path is excluded"
    /// );
    /// ```
    #[must_use]
    pub fn is_excluded_path(&self, def_path: &whitaker_common::SimplePath) -> bool {
        self.exclusions.exclusions.excludes(def_path)
    }
}

#[cfg(test)]
#[path = "tests/config.rs"]
mod tests;
