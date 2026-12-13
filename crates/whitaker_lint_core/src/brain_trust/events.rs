//! The charge vocabulary shared by every brain-trust consumer.
//!
//! One [`CcEvent`] describes everything a single authored HIR node contributes
//! to a method's Sonar cognitive complexity. A classifier decides the event; a
//! [`crate::brain_trust::MethodSinks`] applies it. Splitting the two keeps the
//! HIR mapping (`whitaker_lint_core::hir::sonar`) and the arithmetic in
//! separate, separately testable places.
//!
//! Table 1 of the `brain_type` `ExecPlan` is the mapping from HIR constructs to
//! these events. The `QuestionMark` policy constant is decision D-2's single
//! place of change.

/// What one authored node contributes to a method's complexity.
///
/// # Examples
///
/// ```
/// use whitaker_lint_core::brain_trust::CcEvent;
///
/// assert_ne!(
///     CcEvent::Structural,
///     CcEvent::StructuralNested,
///     "a plain structural event differs from a nested one"
/// );
/// assert_eq!(
///     CcEvent::Fundamental,
///     CcEvent::Fundamental,
///     "equal events compare equal"
/// );
/// ```
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CcEvent {
    /// One structural increment, with no nesting penalty: an `else if` or
    /// `else` branch.
    Structural,
    /// One structural increment plus the current nesting depth. The node's
    /// children are then visited inside a nesting scope.
    StructuralNested,
    /// One structural increment plus the current nesting depth, without
    /// opening another nesting level: the early-return branch that `?`
    /// abbreviates.
    StructuralDepth,
    /// One structural increment with no nesting penalty, whose contents are
    /// still visited one level deeper: an `else` or `else if` branch.
    Hybrid,
    /// One fundamental increment: charged once per operator change in a
    /// connected `&&`/`||` expression, or once for a labelled
    /// `break`/`continue`.
    Fundamental,
    /// Enter a nesting level and charge nothing: an authored closure or
    /// `async` block.
    NestingOnly,
}

/// How much complexity the `?` operator costs.
///
/// Sonar charges nothing for early exits. The maintainer ruled on 15 November
/// 2026 that `?` is a branch, and ADR 0016 applies that ruling to
/// `bumpy_road_function`. This lint follows the same ruling, charging `?` as
/// the authored early-return `if` it abbreviates: one structural increment plus
/// the current nesting increment, without raising the nesting level for the
/// expression that follows.
///
/// Setting this to zero restores the Sonar behaviour, and the EP-M6 calibration
/// run measures both. One named constant keeps the decision revisitable in one
/// place for roadmap items 15.6.1 and 15.6.2.
pub const QUESTION_MARK_CHARGE: usize = 1;

/// Return the event for the current question-mark policy.
///
/// Returns [`CcEvent::StructuralDepth`] when [`QUESTION_MARK_CHARGE`] is
/// non-zero and `None` when it is zero, so a caller need not special-case the
/// policy.
///
/// # Examples
///
/// ```
/// use whitaker_lint_core::brain_trust::{CcEvent, question_mark_event};
///
/// // The charge is one, plus the current depth, without nesting.
/// assert_eq!(
///     question_mark_event(),
///     Some(CcEvent::StructuralDepth),
///     "a non-zero charge produces a structural-depth event"
/// );
/// ```
#[must_use]
pub const fn question_mark_event() -> Option<CcEvent> {
    if QUESTION_MARK_CHARGE == 0 {
        None
    } else {
        Some(CcEvent::StructuralDepth)
    }
}

/// What a method declares before any body event.
///
/// Recording the signature before the body is what makes a bodyless
/// declaration — a required trait method, or a method whose body the adapter
/// could not fetch — contribute its signature types and zero complexity, so the
/// method count phase one counted never diverges from the count phase two
/// reports.
///
/// # Examples
///
/// ```
/// use whitaker_lint_core::brain_trust::MethodDeclaration;
///
/// let declaration = MethodDeclaration::new("parse_all", true, vec![String::from("TokenStream")]);
/// assert!(
///     declaration.has_body,
///     "the declaration records that a body was found"
/// );
/// assert_eq!(
///     declaration.signature_types,
///     vec![String::from("TokenStream")],
///     "the declaration keeps its signature types"
/// );
/// ```
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MethodDeclaration {
    /// The method's declared name.
    pub name: String,
    /// Whether the adapter found a body to walk.
    pub has_body: bool,
    /// The flattened written types of the parameters and return type.
    pub signature_types: Vec<String>,
}

impl MethodDeclaration {
    /// Build a method declaration.
    ///
    /// # Examples
    ///
    /// ```
    /// use whitaker_lint_core::brain_trust::MethodDeclaration;
    ///
    /// let declaration = MethodDeclaration::new("run", false, Vec::new());
    /// assert!(
    ///     !declaration.has_body,
    ///     "a declaration built without a body reports none"
    /// );
    /// ```
    #[must_use]
    pub fn new(name: impl Into<String>, has_body: bool, signature_types: Vec<String>) -> Self {
        Self {
            name: name.into(),
            has_body,
            signature_types,
        }
    }
}
