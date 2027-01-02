//! The body walk that applies the Sonar mapping to one function.
//!
//! [`super::sonar`] says what one node is; this module says where it is
//! charged and at what depth: the `else` branches of an `if`, the failure block
//! of a `let ... else`, the operator changes of a boolean run, and the nesting
//! each construct opens. `brain_type` and `macro_aware_cognitive_complexity`
//! both walk through here, so the two cannot drift into separate mappings.
//!
//! A consumer implements [`SonarWalker`] and forwards its `visit_expr` and
//! `visit_stmt` to [`visit_expr`] and [`visit_stmt`]. It must use
//! [`OnlyBodies`](rustc_middle::hir::nested_filter::OnlyBodies) as its nested
//! filter, so that closure and `async` block bodies are reached and nested
//! items are not.

use std::collections::HashSet;

use rustc_hir::{Expr, ExprKind, HirId, LetStmt, Stmt, StmtKind, intravisit, intravisit::Visitor};

use super::sonar::{boolean_charges, classify_expr, is_loop_scaffolding_span};
use crate::{
    brain_trust::{CcEvent, HasSinks, NestingScope, QUESTION_MARK_CHARGE},
    is_generated,
};

/// A node the walk is about to charge.
#[derive(Clone, Copy, Debug)]
pub enum Charging<'v> {
    /// An `if`, `match`, loop, labelled jump or boolean run.
    Expr(&'v Expr<'v>),
    /// A `let ... else`, charged at its failure block.
    LetElse(&'v Stmt<'v>),
}

/// A visitor that charges one function body under the Sonar model.
///
/// Every method but [`Self::charged_boolean`] has a default that reproduces the
/// plain model with `brain_type`'s charge for `?`.
pub trait SonarWalker<'v>: Visitor<'v, Result = ()> + HasSinks {
    /// The boolean nodes already charged at an ancestor.
    fn charged_boolean(&mut self) -> &mut HashSet<HirId>;

    /// What a `?` costs: zero leaves it free, anything else charges it as the
    /// early-return branch it abbreviates.
    fn question_mark_charge(&self) -> usize { QUESTION_MARK_CHARGE }

    /// Report whether a macro wrote this expression, so that it neither
    /// charges nor nests.
    fn is_macro_written(&mut self, expr: &'v Expr<'v>) -> bool { is_generated(expr.span) }

    /// Record whatever else the consumer collects from one expression.
    fn observe_expr(&mut self, _expr: &'v Expr<'v>, _generated: bool) {}

    /// Record whatever else the consumer collects from one `let`.
    fn observe_local(&mut self, _local: &'v LetStmt<'v>, _generated: bool) {}

    /// Decide whether a node that is about to charge should be walked at all.
    ///
    /// Answering `false` skips the node and everything under it, which is how a
    /// consumer leaves out a second copy of one authored node.
    fn admit(&mut self, _node: Charging<'v>) -> bool { true }

    /// Report whether a closure or `async` block the classifier calls
    /// [`CcEvent::NestingOnly`] should open no nesting level.
    fn is_depthless(&mut self, _expr: &'v Expr<'v>) -> bool { false }
}

/// Charge one expression and then walk its children.
pub fn visit_expr<'v, W: SonarWalker<'v>>(walker: &mut W, expr: &'v Expr<'v>) {
    // `if` needs its own walk: an `else`/`else if` branch charges once as a
    // hybrid construct at the `if`'s own depth, which the generic expression
    // walk cannot express.
    if let ExprKind::If(..) = expr.kind {
        visit_if(walker, expr, false);
        return;
    }

    let generated = walker.is_macro_written(expr);
    walker.observe_expr(expr, generated);

    if visit_boolean(walker, expr) {
        return;
    }

    match classify_expr(expr) {
        Some(CcEvent::StructuralDepth) if walker.question_mark_charge() == 0 => {
            intravisit::walk_expr(walker, expr);
        }
        Some(event) => visit_charged(walker, expr, event, generated),
        None => intravisit::walk_expr(walker, expr),
    }
}

/// Walk one statement, charging a `let ... else` at its failure branch.
pub fn visit_stmt<'v, W: SonarWalker<'v>>(walker: &mut W, stmt: &'v Stmt<'v>) {
    let StmtKind::Let(local) = stmt.kind else {
        intravisit::walk_stmt(walker, stmt);
        return;
    };
    let generated = is_generated(stmt.span);
    walker.observe_local(local, generated);
    // `let ... else` charges here rather than in the expression classifier:
    // the `Let` expression node is also the condition of `if let` and
    // `while let`, where the enclosing `If` or `Loop` already charges, so
    // classifying the node itself would double-count those two forms.
    let Some(else_block) = local.els else {
        intravisit::walk_stmt(walker, stmt);
        return;
    };
    if !walker.admit(Charging::LetElse(stmt)) {
        return;
    }
    intravisit::walk_pat(walker, local.pat);
    // The initializer runs before the pattern can fail, so it is visited at
    // the enclosing depth; only the else block carries the nesting penalty.
    if let Some(initializer) = local.init {
        walker.visit_expr(initializer);
    }
    let mut scope = NestingScope::enter(walker, CcEvent::StructuralNested, generated);
    intravisit::walk_block(&mut *scope, else_block);
}

/// Charge a connected boolean run, returning whether `expr` was boolean.
///
/// A connected `&&`/`||` expression charges once per operator change at its
/// outermost node. The run's nested boolean nodes are recorded when it charges,
/// so they skip re-charging but still walk their children; a boolean run behind
/// a call was never recorded and charges at its own root. Attribution comes
/// from each operator's own origin, not the root's, so a generated wrapper
/// never suppresses an authored operator it captures.
///
/// The charged-set test comes first so an already-charged nested node skips the
/// subtree collection in [`boolean_charges`]. Without that ordering, every node
/// in a long connected run would re-collect its whole subtree, making the walk
/// quadratic in the run length.
fn visit_boolean<'v, W: SonarWalker<'v>>(walker: &mut W, expr: &'v Expr<'v>) -> bool {
    if walker.charged_boolean().contains(&expr.hir_id) {
        intravisit::walk_expr(walker, expr);
        return true;
    }
    let charges = boolean_charges(expr);
    if charges.is_empty() {
        return false;
    }
    if !walker.admit(Charging::Expr(expr)) {
        return true;
    }
    for _ in 0..charges.charge() {
        walker.sinks().on_cc(CcEvent::Fundamental, false);
    }
    for &node in charges.nodes() {
        walker.charged_boolean().insert(node);
    }
    intravisit::walk_expr(walker, expr);
    true
}

/// Charge one classified construct and walk whatever it nests.
///
/// Only constructs that open a nesting level take a scope. A `Structural`
/// charge, a `StructuralDepth` branch (`?`) or a `Fundamental` run adds its
/// increment without nesting the operands it wraps.
fn visit_charged<'v, W: SonarWalker<'v>>(
    walker: &mut W,
    expr: &'v Expr<'v>,
    event: CcEvent,
    generated: bool,
) {
    if event != CcEvent::NestingOnly && !generated && !walker.admit(Charging::Expr(expr)) {
        return;
    }
    match event {
        CcEvent::Structural | CcEvent::StructuralDepth | CcEvent::Fundamental => {
            walker.sinks().on_cc(event, generated);
            intravisit::walk_expr(walker, expr);
        }
        CcEvent::NestingOnly => {
            let depthless = generated || walker.is_depthless(expr);
            let mut scope = NestingScope::nested_only(walker, depthless);
            intravisit::walk_expr(&mut *scope, expr);
        }
        CcEvent::StructuralNested | CcEvent::Hybrid => {
            // `&mut *scope` reborrows the inner visitor; `NestingScope`
            // deliberately does not implement `Visitor`, so the only way to
            // reach one is through that deref, which keeps the sinks and the
            // nesting stack together until the guard drops.
            let mut scope = NestingScope::enter(walker, event, generated);
            intravisit::walk_expr(&mut *scope, expr);
        }
    }
}

/// Visit an `if`, charging its head or an `else`/`else if` branch.
///
/// The head charges as a nested structural increment; every `else if` in the
/// chain and the final `else` charge once as hybrid constructs at the `if`'s
/// own depth. Each branch's contents are visited one level deeper than the
/// enclosing statement, which is what "nests" means in the Sonar model.
fn visit_if<'v, W: SonarWalker<'v>>(walker: &mut W, expr: &'v Expr<'v>, is_else_branch: bool) {
    // The condition check a `while`/`for` lowering wraps around the authored
    // body is scaffolding, not an authored `if`: walk it transparently so it
    // neither charges nor adds a nesting level.
    if is_loop_scaffolding_span(expr.span) {
        intravisit::walk_expr(walker, expr);
        return;
    }
    let ExprKind::If(condition, then_branch, else_branch) = expr.kind else {
        return;
    };
    let generated = walker.is_macro_written(expr);
    walker.observe_expr(expr, generated);
    if !generated && !walker.admit(Charging::Expr(expr)) {
        return;
    }
    let event = if is_else_branch {
        CcEvent::Hybrid
    } else {
        CcEvent::StructuralNested
    };
    {
        let mut scope = NestingScope::enter(walker, event, generated);
        // Walk through the guard so the branch contents see the nesting level
        // it pushed; the reborrow ends when the block does.
        let visitor: &mut W = &mut scope;
        visitor.visit_expr(condition);
        visitor.visit_expr(then_branch);
    }
    let Some(else_expr) = else_branch else {
        return;
    };
    if let ExprKind::If(..) = else_expr.kind {
        visit_if(walker, else_expr, true);
        return;
    }
    let else_generated = is_generated(else_expr.span);
    walker.observe_expr(else_expr, else_generated);
    let mut scope = NestingScope::enter(walker, CcEvent::Hybrid, else_generated);
    let visitor: &mut W = &mut scope;
    visitor.visit_expr(else_expr);
}
