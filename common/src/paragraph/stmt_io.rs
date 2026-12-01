//! Per-statement I/O facts and the builder that reports ill-formed input.
//!
//! A statement fact records the syntactic [`StmtForm`], the locals it defines,
//! kills, uses, and modifies, and the guards that restrict extraction. The
//! builder refuses to repair a def/use overlap silently, so the HIR adapter's
//! boundary check can genuinely fail when its assumptions about rustc do not
//! hold.

use std::collections::{BTreeMap, BTreeSet};

use super::guard::{GuardKind, GuardSet};

/// The syntactic shape of a statement, as far as the paragraph model cares.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StmtForm<L> {
    /// A `let` with a single binding, no `ref`, no subpattern, and no `else`,
    /// such as `let x = init;` or `let mut x: T = init;`.
    SimpleLet {
        /// The binding the statement introduces.
        binding: L,
        /// Whether the binding carries an explicit type ascription.
        is_ascribed: bool,
    },
    /// Any other `let` statement, including destructuring patterns and `else`
    /// blocks.
    PatternLet,
    /// A block-like expression statement without a trailing semicolon.
    Expr,
    /// An expression statement terminated by a semicolon.
    Semi,
    /// A nested item such as a `fn` or `struct` declaration.
    Item,
}

/// How a statement modifies a local in place.
///
/// Every modification keeps part of the previous value, so it is also a read.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MutationKind {
    /// A compound assignment such as `x += e`.
    CompoundAssign,
    /// A write through a projection such as `x.f = e` or `x[i] = e`.
    ProjectionWrite,
    /// A mutable borrow such as `&mut x`, a `ref mut` binding, or a mutable
    /// closure capture.
    MutBorrow,
    /// An auto-referenced `&mut self` method receiver.
    MethodReceiver,
}

impl MutationKind {
    /// Every mutation kind, in declaration order.
    pub const ALL: [Self; 4] = [
        Self::CompoundAssign,
        Self::ProjectionWrite,
        Self::MutBorrow,
        Self::MethodReceiver,
    ];

    /// Returns the single-bit mask that represents this kind.
    #[must_use]
    pub const fn bit(self) -> u8 { 1_u8 << (self as u8) }
}

/// The set of ways one local is modified within a statement.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct MutationKinds(u8);

impl MutationKinds {
    /// Returns the empty set.
    #[must_use]
    pub const fn empty() -> Self { Self(0) }

    /// Returns the set with `kind` added.
    #[must_use]
    pub const fn with(self, kind: MutationKind) -> Self { Self(self.0 | kind.bit()) }

    /// Reports whether `kind` is a member.
    #[must_use]
    pub const fn contains(self, kind: MutationKind) -> bool { self.0 & kind.bit() != 0 }

    /// Reports whether the set has no members.
    #[must_use]
    pub const fn is_empty(self) -> bool { self.0 == 0 }

    /// Iterates the members in [`MutationKind::ALL`] declaration order.
    pub fn iter(self) -> impl Iterator<Item = MutationKind> {
        MutationKind::ALL
            .into_iter()
            .filter(move |kind| self.contains(*kind))
    }
}

impl FromIterator<MutationKind> for MutationKinds {
    /// Collects mutation kinds into a set, discarding duplicates.
    fn from_iter<T: IntoIterator<Item = MutationKind>>(iter: T) -> Self {
        iter.into_iter().fold(Self::empty(), Self::with)
    }
}

/// The I/O facts and guards of one statement.
///
/// `defs` holds the locals the statement introduces, `kills` the free locals
/// it overwrites whole (which may also read it), `uses` the free locals it reads, and
/// `muts` the free locals it modifies in place. [`StmtIo::muts`] is always a
/// subset of [`StmtIo::uses`], because a modification keeps part of the old
/// value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StmtIo<L> {
    form: StmtForm<L>,
    defs: BTreeSet<L>,
    kills: BTreeSet<L>,
    uses: BTreeSet<L>,
    muts: BTreeMap<L, MutationKinds>,
    guards: GuardSet,
}

impl<L: Ord + Copy> StmtIo<L> {
    /// Returns the statement's syntactic form.
    #[must_use]
    pub const fn form(&self) -> StmtForm<L> { self.form }

    /// Returns the locals the statement introduces.
    #[must_use]
    pub const fn defs(&self) -> &BTreeSet<L> { &self.defs }

    /// Returns the free locals the statement overwrites whole.
    ///
    /// A whole-value overwrite may also read the local, as `x = x + 1;` does.
    #[must_use]
    pub const fn kills(&self) -> &BTreeSet<L> { &self.kills }

    /// Returns the free locals the statement reads.
    #[must_use]
    pub const fn uses(&self) -> &BTreeSet<L> { &self.uses }

    /// Returns the free locals the statement modifies in place, with how.
    #[must_use]
    pub const fn muts(&self) -> &BTreeMap<L, MutationKinds> { &self.muts }

    /// Returns the guards recorded for the statement.
    #[must_use]
    pub const fn guards(&self) -> GuardSet { self.guards }

    /// Assembles a fact from raw parts, bypassing the builder's checks.
    ///
    /// Test-only: it lets property generators explore facts that the builder
    /// would reject, which is what the algebra obligations require.
    #[cfg(test)]
    pub(crate) fn from_parts(parts: StmtIoParts<L>) -> Self {
        Self {
            form: parts.form,
            defs: parts.defs,
            kills: parts.kills,
            uses: parts.uses,
            muts: parts.muts,
            guards: parts.guards,
        }
    }
}

/// The raw parts a test assembles into a [`StmtIo`].
#[cfg(test)]
pub(crate) struct StmtIoParts<L> {
    /// The statement's syntactic form.
    pub(crate) form: StmtForm<L>,
    /// The locals the statement introduces.
    pub(crate) defs: BTreeSet<L>,
    /// The free locals the statement overwrites whole.
    pub(crate) kills: BTreeSet<L>,
    /// The free locals the statement reads.
    pub(crate) uses: BTreeSet<L>,
    /// The free locals the statement modifies in place.
    pub(crate) muts: BTreeMap<L, MutationKinds>,
    /// The statement's guards.
    pub(crate) guards: GuardSet,
}

/// A reason [`StmtIoBuilder::build`] rejected a statement.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum StmtIoError<L> {
    /// A local the statement defines is also read, killed, or modified by it.
    #[error("a local was defined and also read, killed, or modified")]
    DefinedAndUsed(L),
    /// A local is both a top-level definition and an internal binding.
    #[error("a local was defined at the top level and also bound inside the statement")]
    DefinedAndInternal(L),
    /// A [`StmtForm::SimpleLet`] recorded a definition for a local other than
    /// its binding, which would break `WF-3`.
    #[error("a simple let statement may only define its own binding")]
    ExtraDefinition(L),
}

/// Accumulates the facts of one statement.
///
/// [`StmtIoBuilder::new`] records the binding of a
/// [`StmtForm::SimpleLet`] as a def. [`StmtIoBuilder::modify`] also records a
/// read, so `muts` is a subset of `uses` by construction. Locals bound inside
/// the statement (nested `let`s, closure parameters, and match arms) are
/// registered with [`StmtIoBuilder::bind_internal`] and removed from every set
/// by [`StmtIoBuilder::build`].
///
/// # Examples
///
/// ```
/// use whitaker_common::paragraph::{StmtForm, StmtIoBuilder};
///
/// let mut builder = StmtIoBuilder::new(StmtForm::Semi);
/// builder.kill("total");
/// builder.read("seed");
///
/// let io = builder
///     .build()
///     .expect("a kill of an unread local is well formed");
/// assert!(io.kills().contains("total"));
/// assert!(io.uses().contains("seed"));
/// ```
#[derive(Clone, Debug)]
pub struct StmtIoBuilder<L> {
    form: StmtForm<L>,
    defs: BTreeSet<L>,
    internal: BTreeSet<L>,
    kills: BTreeSet<L>,
    uses: BTreeSet<L>,
    muts: BTreeMap<L, MutationKinds>,
    guards: GuardSet,
}

impl<L: Ord + Copy> StmtIoBuilder<L> {
    /// Starts a builder for a statement of the given form.
    #[must_use]
    pub fn new(form: StmtForm<L>) -> Self {
        let mut defs = BTreeSet::new();
        if let StmtForm::SimpleLet { binding, .. } = form {
            defs.insert(binding);
        }
        Self {
            form,
            defs,
            internal: BTreeSet::new(),
            kills: BTreeSet::new(),
            uses: BTreeSet::new(),
            muts: BTreeMap::new(),
            guards: GuardSet::empty(),
        }
    }

    /// Records a local the statement introduces.
    pub fn define(&mut self, local: L) { self.defs.insert(local); }

    /// Records a local bound inside the statement but outside the paragraph.
    pub fn bind_internal(&mut self, local: L) { self.internal.insert(local); }

    /// Records a local the statement reads.
    pub fn read(&mut self, local: L) { self.uses.insert(local); }

    /// Records a local the statement overwrites whole; it may also read it.
    pub fn kill(&mut self, local: L) { self.kills.insert(local); }

    /// Records a local the statement modifies in place, which is also a read.
    pub fn modify(&mut self, local: L, kind: MutationKind) {
        self.uses.insert(local);
        let kinds = self.muts.entry(local).or_default();
        *kinds = kinds.with(kind);
    }

    /// Records a guard on the statement.
    pub const fn guard(&mut self, kind: GuardKind) { self.guards = self.guards.with(kind); }

    /// Finishes the statement, reporting an ill-formed fact.
    ///
    /// Internal bindings are removed from every set first. A definition that
    /// remains read, killed, or modified is reported as
    /// [`StmtIoError::DefinedAndUsed`]; otherwise a definition that is also an
    /// internal binding is reported as [`StmtIoError::DefinedAndInternal`];
    /// otherwise a [`StmtForm::SimpleLet`] whose defs are not exactly its
    /// binding is reported as [`StmtIoError::ExtraDefinition`]. When several
    /// apply, the def/use overlap wins, then the internal overlap, and within
    /// each the smallest offending local under [`Ord`] is named, so the
    /// outcome does not depend on the order events arrived in.
    ///
    /// # Errors
    ///
    /// Returns [`StmtIoError::DefinedAndUsed`],
    /// [`StmtIoError::DefinedAndInternal`], or
    /// [`StmtIoError::ExtraDefinition`] as described above.
    pub fn build(mut self) -> Result<StmtIo<L>, StmtIoError<L>> {
        let internal = std::mem::take(&mut self.internal);
        for local in &internal {
            self.kills.remove(local);
            self.uses.remove(local);
            self.muts.remove(local);
        }

        if let Some(local) = self.defs.iter().find(|local| {
            self.uses.contains(*local)
                || self.kills.contains(*local)
                || self.muts.contains_key(*local)
        }) {
            return Err(StmtIoError::DefinedAndUsed(*local));
        }
        if let Some(local) = self.defs.iter().find(|local| internal.contains(*local)) {
            return Err(StmtIoError::DefinedAndInternal(*local));
        }
        if let StmtForm::SimpleLet { binding, .. } = self.form
            && let Some(local) = self.defs.iter().find(|local| **local != binding)
        {
            return Err(StmtIoError::ExtraDefinition(*local));
        }

        Ok(StmtIo {
            form: self.form,
            defs: self.defs,
            kills: self.kills,
            uses: self.uses,
            muts: self.muts,
            guards: self.guards,
        })
    }
}
