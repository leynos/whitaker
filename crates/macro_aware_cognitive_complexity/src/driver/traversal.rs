//! Body selection and the walk that charges it.
//!
//! An `async fn` is unwrapped out of its coroutine closure before scoring, and
//! every other function scores its own body value. The walk itself is the
//! shared Sonar walk; this module adds what is particular to this lint. A `?`
//! is free, a node a macro copied is charged once, and an `async` block or
//! closure the author did not write adds no level of nesting. Authored closures
//! are walked as part of the enclosing function, and nested `fn` items are not.

use std::collections::HashSet;

use rustc_hir::{
    Body,
    ClosureKind,
    CoroutineDesugaring,
    CoroutineKind,
    CoroutineSource,
    Expr,
    ExprKind,
    HirId,
    LoopSource,
    MatchSource,
    Stmt,
    intravisit::Visitor,
};
use rustc_lint::{LateContext, LintContext};
use rustc_middle::{hir::nested_filter::OnlyBodies, ty::TyCtxt};
use rustc_span::Span;
use whitaker_lint_core::{
    brain_trust::{HasSinks, MethodDeclaration, MethodSinks},
    hir::{
        async_fn_body,
        node_origin::node_origin,
        sonar_walk::{self, Charging, SonarWalker},
    },
};

use crate::policy::{
    ChargeLedger,
    Claim,
    Construct,
    Site,
    reads_as_async_block,
    reads_as_closure,
    reads_as_if,
    reads_as_loop,
    reads_as_match,
};

/// Select the expression that roots scoring for `body`.
///
/// An `async fn` hides its authored block inside a compiler-generated
/// coroutine closure. Return `None` when that shape is not found, matching
/// pinned Clippy's refusal to score an unexpected lowering.
pub(super) fn body_root<'tcx>(
    cx: &LateContext<'tcx>,
    body: &'tcx Body<'tcx>,
    is_async: bool,
) -> Option<&'tcx Expr<'tcx>> {
    if is_async {
        async_fn_body(cx, body)
    } else {
        Some(body.value)
    }
}

/// Score one selected body.
pub(super) fn score<'tcx>(cx: &LateContext<'tcx>, root: &'tcx Expr<'tcx>) -> u64 {
    let declaration = MethodDeclaration::new(String::new(), true, Vec::new());
    let mut walker = ComplexityWalker {
        cx,
        sinks: MethodSinks::declare(&declaration),
        ledger: ChargeLedger::default(),
        charged_boolean: HashSet::new(),
    };
    walker.visit_expr(root);
    u64::try_from(walker.sinks.cognitive_complexity_so_far()).unwrap_or(u64::MAX)
}

/// The visitor that charges one function body.
struct ComplexityWalker<'a, 'tcx> {
    cx: &'a LateContext<'tcx>,
    sinks: MethodSinks,
    /// The authored nodes already charged, so a node is charged once.
    ledger: ChargeLedger,
    charged_boolean: HashSet<HirId>,
}

impl HasSinks for ComplexityWalker<'_, '_> {
    fn sinks(&mut self) -> &mut MethodSinks { &mut self.sinks }
}

impl<'v> Visitor<'v> for ComplexityWalker<'_, 'v> {
    // Closure and `async` block bodies are part of the function that holds
    // them; nested items are functions of their own.
    type NestedFilter = OnlyBodies;

    fn maybe_tcx(&mut self) -> TyCtxt<'v> { self.cx.tcx }

    fn visit_expr(&mut self, expr: &'v Expr<'v>) { sonar_walk::visit_expr(self, expr); }

    fn visit_stmt(&mut self, stmt: &'v Stmt<'v>) { sonar_walk::visit_stmt(self, stmt); }
}

impl<'v> SonarWalker<'v> for ComplexityWalker<'_, 'v> {
    fn charged_boolean(&mut self) -> &mut HashSet<HirId> { &mut self.charged_boolean }

    fn question_mark_charge(&self) -> usize { 0 }

    /// Some macros write branches at the author's spans:
    /// `#[tracing::instrument]` puts an `if false { loop {} }` at the
    /// function's name. Source that does not read as the construct shows that
    /// nobody wrote one there.
    fn is_macro_written(&mut self, expr: &'v Expr<'v>) -> bool {
        if node_origin(expr.span).is_generated() {
            return true;
        }
        let written = match expr.kind {
            ExprKind::If(..) => self.reads(expr.span, reads_as_if),
            ExprKind::Match(_, _, MatchSource::Normal) => self.reads(expr.span, reads_as_match),
            ExprKind::Loop(_, _, source, _) if source != LoopSource::Loop => true,
            ExprKind::Loop(..) => self.reads(expr.span, reads_as_loop),
            _ => true,
        };
        !written
    }

    /// A macro that duplicates its argument puts the same authored node in the
    /// expansion more than once, as `tracing` does with its `log` feature.
    fn admit(&mut self, node: Charging<'v>) -> bool {
        let (span, construct) = match node {
            Charging::LetElse(stmt) => (stmt.span, Construct::LetElse),
            Charging::Expr(expr) => (expr.span, construct_of(expr)),
        };
        let site = Site {
            construct,
            lo: span.lo().0,
            hi: span.hi().0,
        };
        self.ledger.claim(site, node_origin(span)) == Claim::First
    }

    fn is_depthless(&mut self, expr: &'v Expr<'v>) -> bool {
        let ExprKind::Closure(closure) = expr.kind else {
            return false;
        };
        match closure.kind {
            ClosureKind::Coroutine(CoroutineKind::Desugared(
                CoroutineDesugaring::Async,
                CoroutineSource::Block,
            )) => !self.reads(expr.span, reads_as_async_block),
            // The body of an `async` closure, which the closure has nested.
            ClosureKind::Coroutine(_) => true,
            ClosureKind::Closure | ClosureKind::CoroutineClosure(_) => {
                !self.reads(expr.span, reads_as_closure)
            }
        }
    }
}

impl ComplexityWalker<'_, '_> {
    /// Apply `predicate` to the source at `span`, taking unreadable source to
    /// be what the author wrote.
    fn reads(&self, span: Span, predicate: fn(&str) -> bool) -> bool {
        self.cx
            .sess()
            .source_map()
            .span_to_snippet(span)
            .map_or(true, |source| predicate(&source))
    }
}

/// Name the construct a charging expression was written as.
const fn construct_of(expr: &Expr<'_>) -> Construct {
    match expr.kind {
        ExprKind::If(..) => Construct::If,
        ExprKind::Match(..) => Construct::Match,
        ExprKind::Loop(..) => Construct::Loop,
        ExprKind::Break(..) | ExprKind::Continue(..) => Construct::Jump,
        _ => Construct::Boolean,
    }
}
