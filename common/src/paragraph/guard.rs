//! Guard kinds and the bitset that records a statement's guards.
//!
//! A guard names a reason a statement may be unsafe or undesirable to move
//! into an extracted helper. The set is a small bitset rather than a group of
//! booleans so policy masks (`reject_closures`, `reject_async`,
//! `skip_external_macro_expansions`) are one [`GuardSet::is_disjoint`] test.

/// A reason a statement may not be safe or desirable to extract.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum GuardKind {
    /// Conditional control flow that stays inside the statement, such as an
    /// `if` or `match`, including one inside a macro expansion.
    Branch,
    /// A loop whose exits stay inside the statement.
    Loop,
    /// An exit that leaves the statement: `return`, `?`, `become`, a `yield`,
    /// or a `break`/`continue` whose target is outside it.
    EscapingExit,
    /// A call that diverges, such as `panic!`.
    Diverging,
    /// An `.await` expression.
    Await,
    /// A closure body.
    Closure,
    /// An `async` block.
    AsyncBlock,
    /// A `let ... else` statement.
    LetElse,
    /// A statement produced by a macro expansion defined in the current crate.
    MacroGenerated,
    /// A statement produced by a macro expansion defined in another crate.
    ExternalMacroGenerated,
}

impl GuardKind {
    /// Every guard kind, in declaration order.
    pub const ALL: [Self; 10] = [
        Self::Branch,
        Self::Loop,
        Self::EscapingExit,
        Self::Diverging,
        Self::Await,
        Self::Closure,
        Self::AsyncBlock,
        Self::LetElse,
        Self::MacroGenerated,
        Self::ExternalMacroGenerated,
    ];

    /// Returns the single-bit mask that represents this kind.
    #[must_use]
    pub const fn bit(self) -> u16 { 1_u16 << (self as u8) }
}

/// A set of guard kinds stored as a bitset.
///
/// # Examples
///
/// ```
/// use whitaker_common::paragraph::{GuardKind, GuardSet};
///
/// let guards = GuardSet::empty()
///     .with(GuardKind::Branch)
///     .with(GuardKind::Await);
///
/// assert!(guards.contains(GuardKind::Branch));
/// assert!(!guards.contains(GuardKind::Loop));
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct GuardSet(u16);

impl GuardSet {
    /// Returns the empty set.
    #[must_use]
    pub const fn empty() -> Self { Self(0) }

    /// Returns the set with `kind` added.
    #[must_use]
    pub const fn with(self, kind: GuardKind) -> Self { Self(self.0 | kind.bit()) }

    /// Reports whether `kind` is a member.
    #[must_use]
    pub const fn contains(self, kind: GuardKind) -> bool { self.0 & kind.bit() != 0 }

    /// Reports whether the set has no members.
    #[must_use]
    pub const fn is_empty(self) -> bool { self.0 == 0 }

    /// Reports whether the two sets share no member.
    ///
    /// This is the policy-mask test: a paragraph is rejected for closures when
    /// its accumulated guards are not disjoint from the closure mask.
    ///
    /// # Examples
    ///
    /// ```
    /// use whitaker_common::paragraph::{GuardKind, GuardSet};
    ///
    /// let branch = GuardSet::empty().with(GuardKind::Branch);
    /// let await_guards = GuardSet::empty().with(GuardKind::Await);
    ///
    /// assert!(branch.is_disjoint(await_guards));
    /// assert!(!branch.is_disjoint(branch));
    /// ```
    #[must_use]
    pub const fn is_disjoint(self, other: Self) -> bool { self.0 & other.0 == 0 }

    /// Returns the union of the two sets.
    #[must_use]
    pub const fn union(self, other: Self) -> Self { Self(self.0 | other.0) }

    /// Iterates the members in [`GuardKind::ALL`] declaration order.
    ///
    /// # Examples
    ///
    /// ```
    /// use whitaker_common::paragraph::{GuardKind, GuardSet};
    ///
    /// let guards: GuardSet = [GuardKind::Loop, GuardKind::Branch].into_iter().collect();
    ///
    /// assert_eq!(
    ///     guards.iter().collect::<Vec<_>>(),
    ///     vec![GuardKind::Branch, GuardKind::Loop],
    /// );
    /// ```
    pub fn iter(self) -> impl Iterator<Item = GuardKind> {
        GuardKind::ALL
            .into_iter()
            .filter(move |kind| self.contains(*kind))
    }
}

impl FromIterator<GuardKind> for GuardSet {
    /// Collects guard kinds into a set, discarding duplicates.
    ///
    /// # Examples
    ///
    /// ```
    /// use whitaker_common::paragraph::{GuardKind, GuardSet};
    ///
    /// let guards: GuardSet = [GuardKind::Branch, GuardKind::Branch].into_iter().collect();
    ///
    /// assert_eq!(guards.iter().count(), 1);
    /// ```
    fn from_iter<T: IntoIterator<Item = GuardKind>>(iter: T) -> Self {
        iter.into_iter().fold(Self::empty(), Self::with)
    }
}
