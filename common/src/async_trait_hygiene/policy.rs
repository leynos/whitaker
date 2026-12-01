//! The naming policy that shapes the family index.
//!
//! The policy decides which traits are native siblings, so it changes the
//! index's contents. It is therefore a suite-level setting: a per-lint
//! configuration table may filter results, but it must not change the policy,
//! or two lints sharing one index would disagree about the same family.

/// Names the native-sibling convention.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FamilyNamingPolicy {
    native_prefix: String,
    allow_cross_module_siblings: bool,
}

impl FamilyNamingPolicy {
    /// Creates a naming policy.
    ///
    /// The prefix is prepended to a dyn-facing trait's name to form its native
    /// sibling's expected name. Siblings may live in another module only when
    /// `allow_cross_module_siblings` is set.
    ///
    /// # Examples
    ///
    /// ```
    /// use whitaker_common::async_trait_hygiene::FamilyNamingPolicy;
    ///
    /// let policy = FamilyNamingPolicy::new("Native", false);
    /// assert_eq!(policy.native_name_for("Tool"), "NativeTool");
    /// assert!(!policy.allows_cross_module_siblings());
    /// ```
    #[must_use]
    pub fn new(native_prefix: impl Into<String>, allow_cross_module_siblings: bool) -> Self {
        Self {
            native_prefix: native_prefix.into(),
            allow_cross_module_siblings,
        }
    }

    /// Returns the native-sibling name prefix.
    ///
    /// # Examples
    ///
    /// ```
    /// use whitaker_common::async_trait_hygiene::FamilyNamingPolicy;
    ///
    /// assert_eq!(FamilyNamingPolicy::default().native_prefix(), "Native");
    /// ```
    #[must_use]
    pub fn native_prefix(&self) -> &str { &self.native_prefix }

    /// Reports whether a native sibling may live in another module.
    #[must_use]
    pub const fn allows_cross_module_siblings(&self) -> bool { self.allow_cross_module_siblings }

    /// Returns the name a dyn-facing trait's native sibling must have.
    ///
    /// # Examples
    ///
    /// ```
    /// use whitaker_common::async_trait_hygiene::FamilyNamingPolicy;
    ///
    /// let policy = FamilyNamingPolicy::new("Native", true);
    /// assert_eq!(policy.native_name_for("Database"), "NativeDatabase");
    /// ```
    #[must_use]
    pub fn native_name_for(&self, dyn_trait_name: &str) -> String {
        let mut name = self.native_prefix.clone();
        name.push_str(dyn_trait_name);
        name
    }
}

impl Default for FamilyNamingPolicy {
    fn default() -> Self { Self::new("Native", false) }
}
