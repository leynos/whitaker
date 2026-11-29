//! Paragraph facts composed over a contiguous range of statements.
//!
//! A [`ParagraphIo`] records every local the paragraph defines and kills, the
//! external inputs it needs, the external locals it modifies, and the guards
//! that restrict extraction. Composition subtracts the locals the earlier
//! paragraph *produces* (defines or kills) from the later paragraph's inputs,
//! which fixes the operand order the backward slicer relies on: with kills,
//! `(needed ∪ uses) \ (defs ∪ kills)` is wrong for `x = x + 1;` while
//! `(needed \ (defs ∪ kills)) ∪ uses` is right.

use std::collections::BTreeSet;

use super::{guard::GuardSet, stmt_io::StmtIo};

/// The composed I/O facts of a contiguous range of statements.
///
/// # Examples
///
/// ```
/// use std::collections::BTreeSet;
///
/// use whitaker_common::paragraph::{ParagraphIo, StmtForm, StmtIoBuilder};
///
/// let mut statement = StmtIoBuilder::new(StmtForm::SimpleLet {
///     binding: "out",
///     is_ascribed: false,
/// });
/// statement.read("seed");
/// let statement = statement.build().expect("a simple let is well formed");
///
/// let paragraph = ParagraphIo::from(&statement);
/// assert_eq!(paragraph.defs(), &BTreeSet::from(["out"]));
/// assert_eq!(paragraph.inputs(), &BTreeSet::from(["seed"]));
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParagraphIo<L> {
    defs: BTreeSet<L>,
    kills: BTreeSet<L>,
    inputs: BTreeSet<L>,
    external_muts: BTreeSet<L>,
    guards: GuardSet,
}

impl<L: Ord + Copy> ParagraphIo<L> {
    /// Returns the empty paragraph, the identity of [`ParagraphIo::followed_by`].
    #[must_use]
    pub const fn empty() -> Self {
        Self {
            defs: BTreeSet::new(),
            kills: BTreeSet::new(),
            inputs: BTreeSet::new(),
            external_muts: BTreeSet::new(),
            guards: GuardSet::empty(),
        }
    }

    /// Returns the locals the paragraph defines.
    #[must_use]
    pub const fn defs(&self) -> &BTreeSet<L> { &self.defs }

    /// Returns the locals the paragraph overwrites whole.
    #[must_use]
    pub const fn kills(&self) -> &BTreeSet<L> { &self.kills }

    /// Returns the locals the paragraph needs from outside.
    #[must_use]
    pub const fn inputs(&self) -> &BTreeSet<L> { &self.inputs }

    /// Returns the external locals the paragraph modifies in place.
    #[must_use]
    pub const fn external_muts(&self) -> &BTreeSet<L> { &self.external_muts }

    /// Returns the guards recorded anywhere in the paragraph.
    #[must_use]
    pub const fn guards(&self) -> GuardSet { self.guards }

    /// Returns the external overwrites: kills that no statement in the
    /// paragraph defines.
    ///
    /// These are the extra outputs the single-output check must reject.
    ///
    /// # Examples
    ///
    /// ```
    /// use whitaker_common::paragraph::{ParagraphIo, StmtForm, StmtIoBuilder};
    ///
    /// let mut statement = StmtIoBuilder::new(StmtForm::Semi);
    /// statement.kill("total");
    /// statement.read("seed");
    /// let paragraph = ParagraphIo::from(&statement.build().expect("well formed"));
    ///
    /// assert_eq!(
    ///     paragraph.external_overwrites(),
    ///     std::collections::BTreeSet::from(["total"]),
    /// );
    /// ```
    #[must_use]
    pub fn external_overwrites(&self) -> BTreeSet<L> {
        self.kills.difference(&self.defs).copied().collect()
    }

    /// Composes this paragraph with the paragraph that follows it.
    ///
    /// Every input the earlier paragraph produces is satisfied, so it drops
    /// out of the later paragraph's contribution.
    ///
    /// # Examples
    ///
    /// ```
    /// use std::collections::BTreeSet;
    ///
    /// use whitaker_common::paragraph::{ParagraphIo, StmtForm, StmtIoBuilder};
    ///
    /// let mut defines_a = StmtIoBuilder::new(StmtForm::SimpleLet {
    ///     binding: "a",
    ///     is_ascribed: false,
    /// });
    /// defines_a.read("seed");
    /// let defines_a = defines_a.build().expect("well formed");
    ///
    /// let mut reads_a = StmtIoBuilder::new(StmtForm::Semi);
    /// reads_a.read("a");
    /// let reads_a = reads_a.build().expect("well formed");
    ///
    /// let paragraph = ParagraphIo::from(&defines_a).followed_by(&ParagraphIo::from(&reads_a));
    /// assert_eq!(paragraph.inputs(), &BTreeSet::from(["seed"]));
    /// assert_eq!(paragraph.defs(), &BTreeSet::from(["a"]));
    /// ```
    #[must_use]
    pub fn followed_by(&self, later: &Self) -> Self {
        let produced = self.produced();
        Self {
            defs: self.defs.union(&later.defs).copied().collect(),
            kills: self.kills.union(&later.kills).copied().collect(),
            inputs: extend_without(&self.inputs, &later.inputs, &produced),
            external_muts: extend_without(&self.external_muts, &later.external_muts, &produced),
            guards: self.guards.union(later.guards),
        }
    }

    /// Composes this paragraph with the statement that precedes it.
    ///
    /// This is the backward construction the slicer uses. When `earlier` both
    /// reads and kills a local, its use survives: the input set becomes
    /// `(needed \ (defs ∪ kills)) ∪ uses`.
    ///
    /// # Examples
    ///
    /// ```
    /// use std::collections::BTreeSet;
    ///
    /// use whitaker_common::paragraph::{ParagraphIo, StmtForm, StmtIoBuilder};
    ///
    /// // `x = x + 1;` reads and kills `x`.
    /// let mut increments = StmtIoBuilder::new(StmtForm::Semi);
    /// increments.read("x");
    /// increments.kill("x");
    /// let increments = increments.build().expect("well formed");
    ///
    /// let paragraph = ParagraphIo::empty().preceded_by(&increments);
    /// assert_eq!(paragraph.inputs(), &BTreeSet::from(["x"]));
    /// ```
    #[must_use]
    pub fn preceded_by(&self, earlier: &StmtIo<L>) -> Self { Self::from(earlier).followed_by(self) }

    /// Summarizes a sequence of statements in source order.
    ///
    /// # Examples
    ///
    /// ```
    /// use std::collections::BTreeSet;
    ///
    /// use whitaker_common::paragraph::{ParagraphIo, StmtForm, StmtIoBuilder};
    ///
    /// let mut first = StmtIoBuilder::new(StmtForm::SimpleLet {
    ///     binding: "a",
    ///     is_ascribed: false,
    /// });
    /// first.read("seed");
    /// let first = first.build().expect("well formed");
    ///
    /// let mut second = StmtIoBuilder::new(StmtForm::SimpleLet {
    ///     binding: "b",
    ///     is_ascribed: false,
    /// });
    /// second.read("a");
    /// let second = second.build().expect("well formed");
    ///
    /// let paragraph = ParagraphIo::summarize([&first, &second]);
    /// assert_eq!(paragraph.defs(), &BTreeSet::from(["a", "b"]));
    /// assert_eq!(paragraph.inputs(), &BTreeSet::from(["seed"]));
    /// ```
    #[must_use]
    pub fn summarize<'a, I>(stmts: I) -> Self
    where
        I: IntoIterator<Item = &'a StmtIo<L>>,
        L: 'a,
    {
        stmts.into_iter().fold(Self::empty(), |summary, stmt| {
            summary.followed_by(&Self::from(stmt))
        })
    }

    /// Returns the locals this paragraph produces: its defs and its kills.
    fn produced(&self) -> BTreeSet<L> { self.defs.union(&self.kills).copied().collect() }
}

impl<L: Ord + Copy> From<&StmtIo<L>> for ParagraphIo<L> {
    /// Lifts one statement fact into a one-statement paragraph.
    fn from(stmt: &StmtIo<L>) -> Self {
        Self {
            defs: stmt.defs().clone(),
            kills: stmt.kills().clone(),
            inputs: stmt.uses().clone(),
            external_muts: stmt.muts().keys().copied().collect(),
            guards: stmt.guards(),
        }
    }
}

/// Extends `target` with the members of `extra` that `excluded` does not hold.
fn extend_without<L: Ord + Copy>(
    target: &BTreeSet<L>,
    extra: &BTreeSet<L>,
    excluded: &BTreeSet<L>,
) -> BTreeSet<L> {
    let mut combined = target.clone();
    combined.extend(extra.difference(excluded).copied());
    combined
}
