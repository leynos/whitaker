//! Deterministic ordering for finalized findings.
//!
//! Findings are emitted in definition-path order so a diff between two runs of
//! the lint against the same crate shows nothing but real change. `DefId` is
//! not `Ord` on the pinned toolchain, so the total order is built from owned
//! scalars, ending in the local definition index which is unique within a
//! crate by construction.

/// The total order applied to findings, and to the subjects behind them.
///
/// The file identifier that ADR 0015 lifecycle rule 3 mentions is deliberately
/// absent: within one compilation the crate-anchored path already determines
/// the file, and roadmap item 6.5.1 adds the location alongside it.
///
/// # Examples
///
/// ```
/// use brain_trait::policy::{OrderKey, SourcePosition};
///
/// let alpha = OrderKey::new("demo::a::Alpha", "Alpha", SourcePosition::new(3, 11), 4);
/// let beta = OrderKey::new("demo::b::Beta", "Beta", SourcePosition::new(9, 11), 7);
/// assert!(
///     alpha < beta,
///     "definition-path order sorts Alpha before Beta"
/// );
/// ```
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct OrderKey {
    /// The crate-anchored definition path of the subject's declaration.
    pub def_path: String,
    /// The subject's declared name, which breaks ties between same-path nodes.
    pub subject_name: String,
    /// One-based source position of the declaration's identifier.
    pub position: SourcePosition,
    /// The subject's local definition index, which makes the order total.
    pub def_index: u32,
}

impl OrderKey {
    /// Build an order key from its parts.
    ///
    /// # Examples
    ///
    /// ```
    /// use brain_trait::policy::{OrderKey, SourcePosition};
    ///
    /// let key = OrderKey::new("demo::Alpha", "Alpha", SourcePosition::new(1, 12), 0);
    /// assert_eq!(
    ///     key.def_path, "demo::Alpha",
    ///     "the key keeps the definition path"
    /// );
    /// assert_eq!(key.def_index, 0, "the key keeps the definition index");
    /// ```
    #[must_use]
    pub fn new(
        def_path: impl Into<String>,
        subject_name: impl Into<String>,
        position: SourcePosition,
        def_index: u32,
    ) -> Self {
        Self {
            def_path: def_path.into(),
            subject_name: subject_name.into(),
            position,
            def_index,
        }
    }
}

/// Where a declaration's identifier starts.
///
/// Line and column always travel together and are the only two scalars in
/// [`OrderKey`] that share a meaning, so pairing them names the concept and
/// keeps the key's constructor within the argument limit.
///
/// # Examples
///
/// ```
/// use brain_trait::policy::SourcePosition;
///
/// let position = SourcePosition::new(3, 11);
/// assert_eq!(position.line, 3, "the line is the first coordinate");
/// assert_eq!(position.column, 11, "the column is the second coordinate");
/// ```
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct SourcePosition {
    /// One-based source line.
    pub line: usize,
    /// One-based source column.
    pub column: usize,
}

impl SourcePosition {
    /// Build a source position.
    ///
    /// # Examples
    ///
    /// ```
    /// use brain_trait::policy::SourcePosition;
    ///
    /// assert_eq!(
    ///     SourcePosition::new(1, 1).line,
    ///     1,
    ///     "the constructor keeps its line"
    /// );
    /// ```
    #[must_use]
    pub const fn new(line: usize, column: usize) -> Self { Self { line, column } }
}
