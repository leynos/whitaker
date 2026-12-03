//! Statement-level reads, internal bindings, and guards.
//!
//! One visitor walks a statement's whole subtree, including nested blocks and
//! closure bodies, but not nested item bodies. Reads are recorded from
//! resolved `Res::Local` paths, internal bindings from binding patterns, and
//! guards from the control-flow expressions a statement contains.

use std::collections::BTreeSet;

use rustc_hir::{
    self as hir,
    HirId,
    ItemLocalId,
    MatchSource,
    QPath,
    YieldSource,
    def::Res,
    intravisit::{self, Visitor},
};
use rustc_lint::LateContext;
use rustc_middle::{
    hir::nested_filter::OnlyBodies,
    ty::{Ty, TyCtxt},
};
use whitaker_common::paragraph::{GuardKind, GuardSet};

use super::classify;

/// The facts one statement's own body contributes.
pub(crate) struct StatementFacts {
    /// Free locals the statement reads.
    pub(crate) uses: BTreeSet<ItemLocalId>,
    /// Locals bound inside the statement but outside the paragraph.
    pub(crate) internal: BTreeSet<ItemLocalId>,
    /// Guards recorded by the statement's expressions.
    pub(crate) guards: GuardSet,
    /// Whether the statement's primary expression has type `!`.
    pub(crate) is_diverging: bool,
}

/// Collects the facts of a `let`, expression, or item statement.
///
/// The top-level `let` pattern is not visited: its bindings are the
/// statement's defs, which the caller records, not internal bindings.
pub(crate) fn collect_statement<'a>(
    cx: &LateContext<'a>,
    stmt: &'a hir::Stmt<'a>,
    internal_params: &BTreeSet<ItemLocalId>,
) -> StatementFacts {
    let mut visitor = FactsVisitor::new(cx, internal_params);
    let is_diverging = match stmt.kind {
        hir::StmtKind::Let(local) => {
            if local.els.is_some() {
                visitor.guard(GuardKind::LetElse);
            }
            if let Some(init) = local.init {
                visitor.visit_expr(init);
            }
            if let Some(els) = local.els {
                visitor.visit_block(els);
            }
            local.init.is_some_and(|init| is_diverging(cx, init))
        }
        hir::StmtKind::Expr(expr) | hir::StmtKind::Semi(expr) => {
            visitor.visit_expr(expr);
            is_diverging(cx, expr)
        }
        hir::StmtKind::Item(_) => false,
    };
    visitor.finish(is_diverging)
}

/// Collects the facts of a block's tail expression.
pub(crate) fn collect_tail<'a>(
    cx: &LateContext<'a>,
    expr: &'a hir::Expr<'a>,
    internal_params: &BTreeSet<ItemLocalId>,
) -> StatementFacts {
    let mut visitor = FactsVisitor::new(cx, internal_params);
    visitor.visit_expr(expr);
    visitor.finish(is_diverging(cx, expr))
}

/// Reports whether a statement's primary expression never completes.
///
/// `return`, `break`, `continue`, `become`, a plain `yield`, and `?` already
/// record an escaping exit, so they are not additionally diverging.
fn is_diverging(cx: &LateContext<'_>, expr: &hir::Expr<'_>) -> bool {
    !is_escape_expr(expr)
        && cx
            .typeck_results()
            .expr_ty_opt(expr)
            .is_some_and(Ty::is_never)
}

/// Reports whether an expression is an explicit escaping exit.
const fn is_escape_expr(expr: &hir::Expr<'_>) -> bool {
    matches!(
        expr.kind,
        hir::ExprKind::Ret(_)
            | hir::ExprKind::Break(..)
            | hir::ExprKind::Continue(_)
            | hir::ExprKind::Become(_)
            | hir::ExprKind::Yield(_, YieldSource::Yield)
            | hir::ExprKind::Match(_, _, MatchSource::TryDesugar(_))
    )
}

/// Reports whether an expression is a bare local path.
const fn is_bare_local(expr: &hir::Expr<'_>) -> bool {
    matches!(
        expr.kind,
        hir::ExprKind::Path(QPath::Resolved(_, path)) if matches!(path.res, Res::Local(_))
    )
}

/// Collects one statement's reads, internal bindings, and guards.
struct FactsVisitor<'a, 'tcx> {
    cx: &'a LateContext<'tcx>,
    uses: BTreeSet<ItemLocalId>,
    internal: BTreeSet<ItemLocalId>,
    guards: GuardSet,
    /// Depth of enclosing closure and coroutine bodies, whose guards are not
    /// the statement's own control flow.
    suppressed: usize,
    /// Loop expressions entered inside the statement.
    loops: Vec<HirId>,
    /// Labelled blocks entered inside the statement.
    labelled_blocks: Vec<HirId>,
}

impl<'a, 'tcx> FactsVisitor<'a, 'tcx> {
    /// Starts a visitor with no facts and no enclosing bodies.
    fn new(cx: &'a LateContext<'tcx>, internal_params: &BTreeSet<ItemLocalId>) -> Self {
        Self {
            cx,
            uses: BTreeSet::new(),
            internal: internal_params.clone(),
            guards: GuardSet::empty(),
            suppressed: 0,
            loops: Vec::new(),
            labelled_blocks: Vec::new(),
        }
    }

    /// Records a guard unless a nested closure or coroutine owns the code.
    const fn guard(&mut self, kind: GuardKind) {
        if self.suppressed == 0 {
            self.guards = self.guards.with(kind);
        }
    }

    /// Reports whether an exit target was entered inside the statement.
    fn is_contained(&self, destination: &hir::Destination) -> bool {
        destination.target_id.is_ok_and(|target| {
            self.loops.contains(&target) || self.labelled_blocks.contains(&target)
        })
    }

    /// Finishes the visitor.
    fn finish(self, is_diverging: bool) -> StatementFacts {
        StatementFacts {
            uses: self.uses,
            internal: self.internal,
            guards: self.guards,
            is_diverging,
        }
    }
}

impl<'tcx> Visitor<'tcx> for FactsVisitor<'_, 'tcx> {
    type NestedFilter = OnlyBodies;

    /// Returns the type context the visitor is walking.
    fn maybe_tcx(&mut self) -> TyCtxt<'tcx> { self.cx.tcx }

    /// Records bindings as internal and visits the pattern's children.
    fn visit_pat(&mut self, pat: &'tcx hir::Pat<'tcx>) {
        if let hir::PatKind::Binding(_, hir_id, ..) = pat.kind {
            self.internal.insert(hir_id.local_id);
        }
        intravisit::walk_pat(self, pat);
    }

    /// Records reads, guards, and body boundaries for one expression.
    fn visit_expr(&mut self, expr: &'tcx hir::Expr<'tcx>) {
        match expr.kind {
            hir::ExprKind::Path(QPath::Resolved(_, path)) => {
                if let Res::Local(hir_id) = path.res {
                    self.uses.insert(hir_id.local_id);
                }
            }
            hir::ExprKind::Assign(lhs, rhs, _) => {
                // A bare local assignment is the kill recorded from
                // `ExprUseVisitor`; reading it here would make
                // `total = compute(seed);` read `total` as well.
                if !is_bare_local(lhs) {
                    self.visit_expr(lhs);
                }
                self.visit_expr(rhs);
                return;
            }
            hir::ExprKind::Match(_, _, source) => {
                if self.visit_desugared_match(expr, source) {
                    return;
                }
            }
            hir::ExprKind::If(..) => self.guard(GuardKind::Branch),
            hir::ExprKind::Loop(_, _, source, _) => {
                self.guard(classify::guard_for_loop_source(source));
                self.loops.push(expr.hir_id);
                intravisit::walk_expr(self, expr);
                self.loops.pop();
                return;
            }
            hir::ExprKind::Block(block, label) => {
                let is_targeted = label.is_some();
                if is_targeted {
                    self.labelled_blocks.push(block.hir_id);
                }
                intravisit::walk_expr(self, expr);
                if is_targeted {
                    self.labelled_blocks.pop();
                }
                return;
            }
            hir::ExprKind::Break(destination, _) | hir::ExprKind::Continue(destination) => {
                if !self.is_contained(&destination) {
                    self.guard(GuardKind::EscapingExit);
                }
            }
            hir::ExprKind::Ret(_) | hir::ExprKind::Become(_) => {
                self.guard(GuardKind::EscapingExit);
            }
            hir::ExprKind::Yield(value, source) => {
                self.guard(classify::guard_for_yield_source(source));
                self.visit_expr(value);
                return;
            }
            hir::ExprKind::Closure(closure) => {
                self.guard(classify::guard_for_closure_kind(closure.kind));
                self.suppressed += 1;
                intravisit::walk_expr(self, expr);
                self.suppressed -= 1;
                return;
            }
            _ => {}
        }
        intravisit::walk_expr(self, expr);
    }
}

impl<'tcx> FactsVisitor<'_, 'tcx> {
    /// Handles a desugared `?` or `.await` match, reporting whether it was one.
    ///
    /// The scrutinee is the user's own operand — `(if flag { a } else { b }).await`
    /// is a branch before it is an await — so it is visited with guard
    /// recording enabled. Only the arms are suppressed: they hold the
    /// compiler-generated loop, `break`, and `yield` that would otherwise be
    /// mistaken for the user's control flow, and their patterns still mark the
    /// desugaring's temporaries as internal bindings.
    fn visit_desugared_match(&mut self, expr: &'tcx hir::Expr<'tcx>, source: MatchSource) -> bool {
        let guard = match source {
            MatchSource::AwaitDesugar => GuardKind::Await,
            MatchSource::TryDesugar(_) => GuardKind::EscapingExit,
            other => {
                if let Some(kind) = classify::guard_for_match_source(other) {
                    self.guard(kind);
                }
                return false;
            }
        };
        self.guard(guard);
        let hir::ExprKind::Match(scrutinee, arms, _) = expr.kind else {
            return false;
        };
        self.visit_expr(scrutinee);
        self.suppressed += 1;
        for arm in arms {
            self.visit_arm(arm);
        }
        self.suppressed -= 1;
        true
    }
}
