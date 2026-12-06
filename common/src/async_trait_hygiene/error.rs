//! The caller-defect errors the family index can report.
//!
//! Only a defect in the *caller* — a duplicate key, a key reused across item
//! kinds, or a reference to a key that was never recorded — is an error. Every
//! state that compiling Rust can produce is representable and queryable
//! (design decision D-4), because a missing sibling, a misplaced adapter, or an
//! ambiguous `Native*` name is exactly what the future lints report.

/// Identifies the kind of fact a key participates in.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FactKind {
    /// A trait item.
    Trait,
    /// An impl item.
    Impl,
    /// A `type` alias item.
    Alias,
    /// A trait method item.
    Method,
    /// A `dyn Trait` use site.
    DynUse,
    /// One end of a supertrait edge.
    Supertrait,
    /// A bound on an impl's type parameter.
    ImplBound,
    /// The alias a method's return type names.
    ReturnAlias,
}

/// Reports a caller defect in a fact set.
///
/// For a given fact set the reported error is deterministic: checks run in a
/// fixed order over sorted structures, and each reports the least offending
/// key. Lint consumers must treat this error as a Whitaker defect, log it and
/// emit no diagnostics, and never panic.
///
/// # Examples
///
/// ```
/// use whitaker_common::async_trait_hygiene::{FactKind, FamilyIndexError};
///
/// let error = FamilyIndexError::UnknownKey {
///     key: 9_u32,
///     expected: FactKind::Trait,
///     referenced_by: FactKind::Supertrait,
/// };
/// assert_eq!(error.key(), &9);
/// ```
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum FamilyIndexError<K> {
    /// A key was recorded twice, either as the same kind or as two kinds.
    #[error("key {key:?} recorded twice: first as {first:?}, then as {second:?}")]
    DuplicateKey {
        /// The key recorded twice.
        key: K,
        /// The kind recorded first.
        first: FactKind,
        /// The kind recorded second.
        second: FactKind,
    },
    /// A fact referenced a key that was never recorded.
    #[error("key {key:?} referenced by {referenced_by:?} is not a recorded {expected:?}")]
    UnknownKey {
        /// The missing key.
        key: K,
        /// The kind the reference required.
        expected: FactKind,
        /// The kind of fact that made the reference.
        referenced_by: FactKind,
    },
}

impl<K> FamilyIndexError<K> {
    /// Returns the offending key, whichever variant this is.
    ///
    /// # Examples
    ///
    /// ```
    /// use whitaker_common::async_trait_hygiene::{FactKind, FamilyIndexError};
    ///
    /// let error = FamilyIndexError::DuplicateKey {
    ///     key: 4_u32,
    ///     first: FactKind::Trait,
    ///     second: FactKind::Impl,
    /// };
    /// assert_eq!(error.key(), &4);
    /// ```
    #[must_use]
    pub const fn key(&self) -> &K {
        match self {
            Self::DuplicateKey { key, .. } | Self::UnknownKey { key, .. } => key,
        }
    }
}
