//! Classifies lint-level attributes that suppress dead-code reporting.
//!
//! This is the pure policy kernel behind `test_support_dead_code`. It takes a
//! lint-level attribute as the compiler adapter extracted it (a level and the
//! lint names it lists) and answers whether it suppresses dead code, and how
//! specifically (`DEC-006`). It knows nothing about rustc, the AST, or where
//! the attribute was written.

/// A lint-level attribute's level.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum LintLevel {
    /// `allow`, which silences a lint.
    Allow,
    /// `expect`, which silences a lint and warns when nothing fires.
    Expect,
    /// `warn`, which lowers a lint to a warning.
    Warn,
    /// `deny`, which raises a lint to an error.
    Deny,
    /// `forbid`, which raises a lint to an error and blocks overriding it.
    Forbid,
}

impl LintLevel {
    /// Parses a lint level from its attribute name.
    ///
    /// # Examples
    ///
    /// ```
    /// use whitaker_common::test_support_dead_code::suppression::LintLevel;
    ///
    /// assert_eq!(
    ///     LintLevel::from_attribute_name("allow"),
    ///     Some(LintLevel::Allow)
    /// );
    /// assert_eq!(LintLevel::from_attribute_name("dead_code"), None);
    /// ```
    #[must_use]
    pub fn from_attribute_name(name: &str) -> Option<Self> {
        match name {
            "allow" => Some(Self::Allow),
            "expect" => Some(Self::Expect),
            "warn" => Some(Self::Warn),
            "deny" => Some(Self::Deny),
            "forbid" => Some(Self::Forbid),
            _ => None,
        }
    }
}

/// A lint-level attribute, as extracted from the abstract syntax tree.
///
/// The names are kept as written, because a tool-qualified path such as
/// `clippy::dead_code` must not match a bare `dead_code`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LintLevelAttribute {
    level: LintLevel,
    names: Vec<String>,
}

impl LintLevelAttribute {
    /// Builds an attribute from a level and the lint names it lists.
    ///
    /// # Examples
    ///
    /// ```
    /// use whitaker_common::test_support_dead_code::suppression::{LintLevel, LintLevelAttribute};
    ///
    /// let attribute = LintLevelAttribute::new(LintLevel::Allow, [String::from("dead_code")]);
    /// assert_eq!(attribute.level(), LintLevel::Allow);
    /// assert_eq!(attribute.names(), ["dead_code"]);
    /// ```
    #[must_use]
    pub fn new(level: LintLevel, names: impl IntoIterator<Item = String>) -> Self {
        Self {
            level,
            names: names.into_iter().collect(),
        }
    }

    /// Returns the attribute's lint level.
    #[must_use]
    pub const fn level(&self) -> LintLevel { self.level }

    /// Returns the lint names the attribute lists, in source order.
    #[must_use]
    pub fn names(&self) -> &[String] { &self.names }
}

/// Which dead-code lint name a suppression covers.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum DeadCodeCoverage {
    /// `dead_code`, the lint itself.
    DeadCode,
    /// `unused_tuple_struct_fields`, renamed to `dead_code` and still applied.
    RenamedAlias,
    /// `unused`, the group that contains `dead_code`.
    UnusedGroup,
}

/// A lint level that suppresses rather than raises.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum SuppressingLevel {
    /// `allow`.
    Allow,
    /// `expect`.
    Expect,
}

/// A classified dead-code suppression.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DeadCodeSuppression {
    level: SuppressingLevel,
    coverage: DeadCodeCoverage,
}

impl DeadCodeSuppression {
    /// Returns the suppressing level.
    #[must_use]
    pub const fn level(&self) -> SuppressingLevel { self.level }

    /// Returns how specifically the suppression names dead code.
    #[must_use]
    pub const fn coverage(&self) -> DeadCodeCoverage { self.coverage }
}

/// Classifies a lint-level attribute as a dead-code suppression, if it is one.
///
/// Only `allow` and `expect` suppress. A name matches only exactly: an empty
/// name, a tool-qualified name, `warnings`, and unrelated lints never do.
/// When more than one suppressing name is present, the most specific wins:
/// `dead_code`, then `unused_tuple_struct_fields`, then `unused`.
///
/// # Examples
///
/// ```
/// use whitaker_common::test_support_dead_code::suppression::{
///     DeadCodeCoverage,
///     LintLevel,
///     LintLevelAttribute,
///     dead_code_suppression,
/// };
///
/// let attribute = LintLevelAttribute::new(LintLevel::Allow, [String::from("unused")]);
/// assert_eq!(
///     dead_code_suppression(&attribute).map(|s| s.coverage()),
///     Some(DeadCodeCoverage::UnusedGroup),
/// );
/// let warn = LintLevelAttribute::new(LintLevel::Warn, [String::from("dead_code")]);
/// assert!(dead_code_suppression(&warn).is_none());
/// ```
#[must_use]
pub fn dead_code_suppression(attribute: &LintLevelAttribute) -> Option<DeadCodeSuppression> {
    let level = match attribute.level() {
        LintLevel::Allow => SuppressingLevel::Allow,
        LintLevel::Expect => SuppressingLevel::Expect,
        LintLevel::Warn | LintLevel::Deny | LintLevel::Forbid => return None,
    };
    let coverage = most_specific_coverage(&attribute.names)?;
    Some(DeadCodeSuppression { level, coverage })
}

/// Picks the most specific dead-code coverage among `names`, if any.
fn most_specific_coverage(names: &[String]) -> Option<DeadCodeCoverage> {
    let has = |wanted: &str| names.iter().any(|name| name == wanted);
    if has("dead_code") {
        Some(DeadCodeCoverage::DeadCode)
    } else if has("unused_tuple_struct_fields") {
        Some(DeadCodeCoverage::RenamedAlias)
    } else if has("unused") {
        Some(DeadCodeCoverage::UnusedGroup)
    } else {
        None
    }
}

#[cfg(test)]
#[path = "suppression/tests.rs"]
mod tests;
