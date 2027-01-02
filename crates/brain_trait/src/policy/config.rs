//! Configuration for the `brain_trait` lint.
//!
//! Settings come from a `[brain_trait]` table in `dylint.toml`. The same table
//! is what roadmap item 6.6.1 will map a `whitaker.toml` section onto, so this
//! type is the single configuration schema rather than one of two.
//!
//! Threshold values are accepted unvalidated, including zero and a warn
//! threshold above its deny counterpart. That matches the shipped
//! `BrainTraitThresholdsBuilder` and the `brain_type` precedent: a caller who
//! configures nonsense gets the policy they asked for, and the gate's
//! soundness proof covers every configuration rather than a validated subset.

use serde::Deserialize;
use whitaker_common::brain_trait_metrics::evaluation::{
    BrainTraitThresholds,
    BrainTraitThresholdsBuilder,
};
use whitaker_lint_core::path_exclusion::{PathExclusions, PathExclusionsBuild};

/// Default cap on the method count for which decomposition advice is computed.
pub const DEFAULT_MAX_METHODS_FOR_ADVICE: usize = 128;

/// The `[brain_trait]` configuration table.
///
/// Unknown keys are rejected so a misspelled threshold fails loudly instead of
/// silently taking its default.
///
/// # Examples
///
/// ```
/// use brain_trait::policy::BrainTraitConfig;
///
/// let config: BrainTraitConfig = toml::from_str("methods_warn = 25").expect("valid table");
/// assert_eq!(
///     config.methods_warn, 25,
///     "the configured warn threshold is read"
/// );
/// assert_eq!(config.methods_deny, 30, "unset keys keep their defaults");
/// ```
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct BrainTraitConfig {
    /// Total method count at or above which the warn rule's method condition
    /// is met.
    pub methods_warn: usize,
    /// Total method count at or above which the deny rule triggers.
    pub methods_deny: usize,
    /// Default method CC sum at or above which the warn rule's complexity
    /// condition is met.
    pub default_cc_warn: usize,
    /// Cap above which decomposition advice is omitted; zero disables advice.
    pub max_methods_for_advice: usize,
    /// Crate names whose traits are never judged.
    pub excluded_crates: Vec<String>,
    /// Crate-anchored paths whose traits are never judged.
    pub excluded_paths: Vec<String>,
}

impl Default for BrainTraitConfig {
    /// Return the configuration with the shipped defaults.
    fn default() -> Self {
        Self {
            methods_warn: 20,
            methods_deny: 30,
            default_cc_warn: 40,
            max_methods_for_advice: DEFAULT_MAX_METHODS_FOR_ADVICE,
            excluded_crates: Vec::new(),
            excluded_paths: Vec::new(),
        }
    }
}

impl BrainTraitConfig {
    /// Convert the table into the settings the policy uses.
    ///
    /// Malformed `excluded_paths` entries are reported through the returned
    /// build so the driver can warn about each under the lint's log target.
    ///
    /// # Examples
    ///
    /// ```
    /// use brain_trait::policy::BrainTraitConfig;
    ///
    /// let settings = BrainTraitConfig::default().into_settings();
    /// assert_eq!(
    ///     settings.thresholds.methods_warn(),
    ///     20,
    ///     "the default warn threshold passes through"
    /// );
    /// assert!(
    ///     settings.exclusions.exclusions.is_empty(),
    ///     "default settings exclude no paths"
    /// );
    /// ```
    #[must_use]
    pub fn into_settings(self) -> BrainTraitSettings {
        let thresholds = BrainTraitThresholdsBuilder::new()
            .methods_warn(self.methods_warn)
            .methods_deny(self.methods_deny)
            .default_cc_warn(self.default_cc_warn)
            .build();
        let exclusions = PathExclusions::build(&self.excluded_paths);

        BrainTraitSettings {
            thresholds,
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
/// use brain_trait::policy::BrainTraitConfig;
///
/// let settings = BrainTraitConfig::default().into_settings();
/// assert_eq!(
///     settings.max_methods_for_advice, 128,
///     "the default advice cap is 128"
/// );
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BrainTraitSettings {
    /// Thresholds consumed by the shipped `evaluate_brain_trait`.
    pub thresholds: BrainTraitThresholds,
    /// Cap above which decomposition advice is omitted; zero disables advice.
    pub max_methods_for_advice: usize,
    /// Crate names whose traits are never judged.
    pub excluded_crates: Vec<String>,
    /// Path exclusion set plus the entries rejected while building it.
    pub exclusions: PathExclusionsBuild,
}

impl BrainTraitSettings {
    /// Return `true` when `crate_name` is excluded from the lint.
    ///
    /// # Examples
    ///
    /// ```
    /// use brain_trait::policy::{BrainTraitConfig, BrainTraitSettings};
    ///
    /// let config = BrainTraitConfig {
    ///     excluded_crates: vec![String::from("test_utils")],
    ///     ..BrainTraitConfig::default()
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
    /// use brain_trait::policy::BrainTraitConfig;
    /// use whitaker_common::SimplePath;
    ///
    /// let config = BrainTraitConfig {
    ///     excluded_paths: vec![String::from("my_app::legacy")],
    ///     ..BrainTraitConfig::default()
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
