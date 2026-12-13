//! Balanced nesting enforced by the borrow checker.
//!
//! ADR 0015 capture rule 5 assumes nesting is "entered and left across separate
//! visitor callbacks", which describes `check_expr`/`check_expr_post`. With
//! `rustc_hir::intravisit`, push, walk and pop happen in one stack frame, and
//! `walk_expr` needs the whole visitor mutably, so a guard that borrows only
//! the sinks does not compile (`E0499`). The guard therefore borrows the
//! visitor.
//!
//! A visitor that wants balanced nesting writes:
//!
//! ```ignore
//! let mut scope = NestingScope::enter(self, event, origin);
//! intravisit::walk_expr(&mut *scope, expr);
//! ```
//!
//! Every inner visit takes its own scope from the reborrow, so the borrow
//! checker forces last-in, first-out release. [`NestingScope`] is the only path
//! to `push_nesting`, which is what makes "balanced by construction" a property
//! rather than a convention.

use std::ops::{Deref, DerefMut};

use super::{CcEvent, MethodSinks};

/// A visitor that owns a [`MethodSinks`].
///
/// The trait exists so [`NestingScope`] can reach the sinks through a visitor
/// without knowing what else the visitor holds.
///
/// # Examples
///
/// ```
/// use whitaker_lint_core::brain_trust::{HasSinks, MethodDeclaration, MethodSinks};
///
/// struct Recorder {
///     sinks: MethodSinks,
/// }
///
/// impl HasSinks for Recorder {
///     fn sinks(&mut self) -> &mut MethodSinks { &mut self.sinks }
/// }
///
/// let mut recorder = Recorder {
///     sinks: MethodSinks::declare(&MethodDeclaration::new("run", true, Vec::new())),
/// };
/// recorder
///     .sinks()
///     .on_cc(whitaker_lint_core::brain_trust::CcEvent::Structural, false);
/// assert_eq!(
///     recorder.sinks.cognitive_complexity_so_far(),
///     1,
///     "one structural event charges one"
/// );
/// ```
pub trait HasSinks {
    /// Borrow the visitor's sinks.
    fn sinks(&mut self) -> &mut MethodSinks;
}

/// A nesting level held for as long as the guard lives.
///
/// Entering pushes; dropping pops. Generated nodes are pushed as generated
/// levels, which the underlying builder counts but excludes from the effective
/// depth, so a macro cannot add a nesting penalty.
///
/// # Examples
///
/// ```
/// use whitaker_lint_core::brain_trust::{
///     CcEvent,
///     HasSinks,
///     MethodDeclaration,
///     MethodSinks,
///     NestingScope,
/// };
///
/// struct Visitor {
///     sinks: MethodSinks,
/// }
///
/// impl HasSinks for Visitor {
///     fn sinks(&mut self) -> &mut MethodSinks { &mut self.sinks }
/// }
///
/// let mut visitor = Visitor {
///     sinks: MethodSinks::declare(&MethodDeclaration::new("run", true, Vec::new())),
/// };
/// {
///     let mut scope = NestingScope::enter(&mut visitor, CcEvent::StructuralNested, false);
///     scope.sinks().on_cc(CcEvent::StructuralNested, false);
/// }
/// assert_eq!(
///     visitor.sinks.cognitive_complexity_so_far(),
///     3,
///     "outer (1 + 0) then inner (1 + 1)",
/// );
/// ```
pub struct NestingScope<'a, V: HasSinks> {
    visitor: &'a mut V,
    charge: Option<CcEvent>,
    is_generated: bool,
}

impl<'a, V: HasSinks> NestingScope<'a, V> {
    /// Push a nesting level, charging `event` at the outer depth.
    ///
    /// # Examples
    ///
    /// ```
    /// use whitaker_lint_core::brain_trust::{
    ///     CcEvent,
    ///     HasSinks,
    ///     MethodDeclaration,
    ///     MethodSinks,
    ///     NestingScope,
    /// };
    ///
    /// struct Visitor {
    ///     sinks: MethodSinks,
    /// }
    /// impl HasSinks for Visitor {
    ///     fn sinks(&mut self) -> &mut MethodSinks { &mut self.sinks }
    /// }
    ///
    /// let mut visitor = Visitor {
    ///     sinks: MethodSinks::declare(&MethodDeclaration::new("run", true, Vec::new())),
    /// };
    /// let scope = NestingScope::enter(&mut visitor, CcEvent::StructuralNested, false);
    /// drop(scope);
    /// ```
    pub fn enter(visitor: &'a mut V, charge: CcEvent, is_generated: bool) -> Self {
        visitor.sinks().on_cc(charge, is_generated);
        visitor.sinks().enter_nesting(is_generated);
        Self {
            visitor,
            charge: Some(charge),
            is_generated,
        }
    }

    /// Push a nesting level that charges nothing, such as an authored closure.
    ///
    /// # Examples
    ///
    /// ```
    /// use whitaker_lint_core::brain_trust::{HasSinks, MethodDeclaration, MethodSinks, NestingScope};
    ///
    /// struct Visitor {
    ///     sinks: MethodSinks,
    /// }
    /// impl HasSinks for Visitor {
    ///     fn sinks(&mut self) -> &mut MethodSinks { &mut self.sinks }
    /// }
    ///
    /// let mut visitor = Visitor {
    ///     sinks: MethodSinks::declare(&MethodDeclaration::new("run", true, Vec::new())),
    /// };
    /// drop(NestingScope::nested_only(&mut visitor, false));
    /// assert_eq!(
    ///     visitor.sinks.cognitive_complexity_so_far(),
    ///     0,
    ///     "a nesting-only scope charges nothing"
    /// );
    /// ```
    pub fn nested_only(visitor: &'a mut V, is_generated: bool) -> Self {
        visitor.sinks().enter_nesting(is_generated);
        Self {
            visitor,
            charge: None,
            is_generated,
        }
    }

    /// Return the charge this scope applied, if any.
    #[must_use]
    pub const fn charge(&self) -> Option<CcEvent> { self.charge }

    /// Return whether this scope is a generated level.
    #[must_use]
    pub const fn is_generated(&self) -> bool { self.is_generated }
}

impl<V: HasSinks> Deref for NestingScope<'_, V> {
    type Target = V;

    /// Borrow the visitor behind the scope.
    fn deref(&self) -> &V { self.visitor }
}

impl<V: HasSinks> DerefMut for NestingScope<'_, V> {
    /// Borrow the visitor mutably behind the scope.
    fn deref_mut(&mut self) -> &mut V { self.visitor }
}

impl<V: HasSinks> Drop for NestingScope<'_, V> {
    /// Pop the nesting level when the scope leaves its block.
    fn drop(&mut self) { self.visitor.sinks().leave_nesting(); }
}

#[cfg(test)]
#[path = "nesting/tests.rs"]
mod tests;
