//! Phase two: the deep-capture adapter.
//!
//! ADR 0015 capture rule 3 is satisfied by recorded identity: phase one
//! recorded each method's local definition index together with the `LocalDefId`
//! behind it, so phase two revisits exactly the declarations phase one counted.
//! The adapter never decides *whether* to capture; the policy's port call
//! decides that.
//!
//! The visitor classifies each node's origin once with `is_generated` and
//! forwards events. Nesting goes through [`NestingScope`], so the borrow
//! checker forces last-in, first-out release rather than trusting the walk to
//! balance its pushes.

use std::collections::BTreeMap;

use rustc_hir as hir;
use rustc_hir::{
    Expr,
    ExprKind,
    Node,
    Stmt,
    StmtKind,
    def_id::LocalDefId,
    intravisit::{self, Visitor},
};
use rustc_lint::LateContext;
use rustc_middle::{hir::nested_filter::OnlyBodies, ty::TyCtxt};
use whitaker_common::{
    brain_type_metrics::ForeignReferenceSet,
    decomposition_advice::MethodProfileBuilder,
    lcom4::MethodInfo,
};
use whitaker_lint_core::{
    brain_trust::{CcEvent, HasSinks, MethodDeclaration, MethodSinks, NestingScope},
    hir::{
        async_fn_body,
        sonar::{boolean_charges, classify_expr, is_loop_scaffolding_span},
    },
    is_generated,
};

mod effects;
mod logical;
mod self_call;

use super::paths;
use crate::policy::{CapturedMethod, DeepCapture, PhaseOneMethod};

/// The HIR-backed [`DeepCapture`] implementation.
pub(super) struct HirDeepCapture<'a, 'tcx> {
    /// The lint context phase two runs under.
    pub(super) cx: &'a LateContext<'tcx>,
    /// The `LocalDefId` behind each phase-one definition index.
    pub(super) declarations: &'a BTreeMap<u32, LocalDefId>,
}

impl DeepCapture<hir::HirId> for HirDeepCapture<'_, '_> {
    /// Walk one recorded method's body into the capture sinks.
    fn capture_method(
        &mut self,
        _subject: &hir::HirId,
        method: &PhaseOneMethod,
        foreign: &mut ForeignReferenceSet,
    ) -> CapturedMethod {
        let Some(&local_def_id) = self.declarations.get(&method.def_index) else {
            return declaration_only_capture(method);
        };
        let Node::ImplItem(impl_item) = self.cx.tcx.hir_node_by_def_id(local_def_id) else {
            return declaration_only_capture(method);
        };
        let hir::ImplItemKind::Fn(sig, body_id) = impl_item.kind else {
            return declaration_only_capture(method);
        };

        let declaration = MethodDeclaration::new(
            method.name.clone(),
            true,
            paths::signature_type_names(sig.decl),
        );
        let sinks = MethodSinks::declare(&declaration);

        let body = self.cx.tcx.hir_body(body_id);
        let def_id = impl_item.owner_id.to_def_id();
        let authored_root = if self.cx.tcx.asyncness(def_id).is_async() {
            async_fn_body(self.cx, body)
        } else {
            Some(body.value)
        };

        if let Some(root) = authored_root {
            let mut visitor = MethodVisitor {
                cx: self.cx,
                sinks,
                foreign,
                consumed_self: std::collections::HashSet::new(),
                charged_boolean: std::collections::HashSet::new(),
            };
            visitor.visit_expr(root);
            return to_captured(visitor.sinks.finish(visitor.foreign));
        }

        to_captured(sinks.finish(foreign))
    }
}

/// Convert the capture core's payload into the policy port's payload.
///
/// The two types are structurally identical and deliberately separate: the core
/// is shared with `brain_trait` and the Sonar model, while the port is
/// `brain_type`'s own boundary. One conversion here keeps both honest.
fn to_captured(captured: whitaker_lint_core::brain_trust::CapturedMethod) -> CapturedMethod {
    CapturedMethod::new(
        captured.cognitive_complexity,
        captured.info,
        captured.profile,
    )
}

/// Capture a method whose body could not be fetched.
///
/// The port is infallible so the method count never diverges between the
/// phases (VP-R). A declaration-only capture contributes the method's name and
/// zero complexity, which is what a bodyless declaration contributes too.
fn declaration_only_capture(method: &PhaseOneMethod) -> CapturedMethod {
    CapturedMethod::new(
        0,
        MethodInfo::new(
            method.name.clone(),
            std::collections::BTreeSet::new(),
            std::collections::BTreeSet::new(),
        ),
        MethodProfileBuilder::new(method.name.clone()).build(),
    )
}

/// The body visitor: one sinks owner, one nesting scope per construct.
struct MethodVisitor<'a, 'tcx> {
    cx: &'a LateContext<'tcx>,
    sinks: MethodSinks,
    foreign: &'a mut ForeignReferenceSet,
    /// `HirId`s of `self` expressions already accounted for as the base of a
    /// field projection or a `self`-receiver call.
    ///
    /// `walk_expr` descends into a projection's base, so the bare `self` in
    /// `self.field` would otherwise also be recorded as a whole-`self` use.
    /// That single extra record is enough to join every method into one LCOM4
    /// component and defeat the metric entirely.
    consumed_self: std::collections::HashSet<hir::HirId>,
    /// Boolean nodes whose run was already charged at an ancestor root.
    ///
    /// A connected `&&`/`||` run charges once per operator change at its
    /// outermost node. `intravisit` still reaches the run's nested boolean
    /// nodes, so each is marked here and skipped rather than charged again.
    charged_boolean: std::collections::HashSet<hir::HirId>,
}

impl HasSinks for MethodVisitor<'_, '_> {
    /// Borrow the sinks the visitor charges through.
    fn sinks(&mut self) -> &mut MethodSinks { &mut self.sinks }
}

impl<'v> Visitor<'v> for MethodVisitor<'_, 'v> {
    // Closure and `async` block bodies are separate bodies, not child
    // expressions, so the default filter would never reach them and their
    // branching and `self` uses would vanish from the metrics (D-2, D-11).
    // Anonymous-const bodies are visited by the same filter; they are authored
    // code inside the method, so their events count like any other.
    type NestedFilter = OnlyBodies;

    /// Return the type context the nested-body walk needs.
    fn maybe_tcx(&mut self) -> TyCtxt<'v> { self.cx.tcx }

    /// Visit one expression, charging its own construct and then its children.
    fn visit_expr(&mut self, expr: &'v Expr<'v>) {
        // `if` needs its own walk: an `else`/`else if` branch charges once as
        // a hybrid construct at the `if`'s own depth, which the generic
        // expression walk cannot express.
        if let ExprKind::If(..) = expr.kind {
            self.visit_if(expr, false);
            return;
        }

        let generated = is_generated(expr.span);
        self.record_side_effects(expr, generated);

        if self.visit_boolean(expr) {
            return;
        }

        match classify_expr(expr) {
            Some(event) => self.visit_charged(expr, event, generated),
            None => intravisit::walk_expr(self, expr),
        }
    }

    /// Visit one statement, charging a `let ... else` at its failure branch.
    fn visit_stmt(&mut self, stmt: &'v Stmt<'v>) {
        let StmtKind::Let(local) = stmt.kind else {
            intravisit::walk_stmt(self, stmt);
            return;
        };
        let generated = is_generated(stmt.span);
        self.record_written_local_type(local.ty, generated);
        // `let ... else` charges here rather than in the expression
        // classifier: the `Let` expression node is also the condition of
        // `if let` and `while let`, where the enclosing `If` or `Loop` already
        // charges, so classifying the node itself would double-count those two
        // forms.
        let Some(else_block) = local.els else {
            intravisit::walk_stmt(self, stmt);
            return;
        };
        intravisit::walk_pat(self, local.pat);
        // The initializer runs before the pattern can fail, so it is visited at
        // the enclosing depth; only the else block carries the nesting penalty.
        if let Some(initializer) = local.init {
            self.visit_expr(initializer);
        }
        let mut scope = NestingScope::enter(self, CcEvent::StructuralNested, generated);
        intravisit::walk_block(&mut *scope, else_block);
    }
}

impl<'v> MethodVisitor<'_, 'v> {
    /// Charge a connected boolean run, returning whether `expr` was boolean.
    ///
    /// A connected `&&`/`||` expression charges once per operator change at its
    /// outermost node. The run's nested boolean nodes are recorded when it
    /// charges, so they skip re-charging but still walk their children; a
    /// boolean run behind a call was never recorded and charges at its own root.
    /// Attribution comes from each operator's own origin, not the root's, so a
    /// generated wrapper never suppresses an authored operator it captures.
    ///
    /// The charged-set test comes first so an already-charged nested node skips
    /// the subtree collection in [`boolean_charges`]. Without that ordering,
    /// every node in a long connected run would re-collect its whole subtree,
    /// making the walk quadratic in the run length.
    fn visit_boolean(&mut self, expr: &'v Expr<'v>) -> bool {
        if self.charged_boolean.contains(&expr.hir_id) {
            intravisit::walk_expr(self, expr);
            return true;
        }
        if boolean_charges(expr).is_empty() {
            return false;
        }
        self.visit_logical_run(expr);
        intravisit::walk_expr(self, expr);
        true
    }

    /// Charge one classified construct and walk whatever it nests.
    ///
    /// Only constructs that open a nesting level take a scope. A `Structural`
    /// charge, a `StructuralDepth` branch (`?`) or a `Fundamental` run adds its
    /// increment without nesting the operands it wraps; the reference model in
    /// `nesting/tests.rs` states the same rule, and the property test holds the
    /// two together.
    fn visit_charged(&mut self, expr: &'v Expr<'v>, event: CcEvent, generated: bool) {
        match event {
            CcEvent::Structural | CcEvent::StructuralDepth | CcEvent::Fundamental => {
                self.sinks.on_cc(event, generated);
                intravisit::walk_expr(self, expr);
            }
            CcEvent::NestingOnly => {
                let mut scope = NestingScope::nested_only(self, generated);
                intravisit::walk_expr(&mut *scope, expr);
            }
            CcEvent::StructuralNested | CcEvent::Hybrid => {
                // `&mut *scope` reborrows the inner visitor; `NestingScope`
                // deliberately does not implement `Visitor`, so the only way
                // to reach one is through that deref, which keeps the sinks
                // and the nesting stack together until the guard drops.
                let mut scope = NestingScope::enter(self, event, generated);
                intravisit::walk_expr(&mut *scope, expr);
            }
        }
    }

    /// Visit an `if`, charging its head or an `else`/`else if` branch.
    ///
    /// The head charges as a nested structural increment; every `else if` in
    /// the chain and the final `else` charge once as hybrid constructs at the
    /// `if`'s own depth. Each branch's contents are visited one level deeper
    /// than the enclosing statement, which is what "nests" means in the Sonar
    /// model.
    fn visit_if(&mut self, expr: &'v Expr<'v>, is_else_branch: bool) {
        // The condition check a `while`/`for` lowering wraps around the authored
        // body is scaffolding, not an authored `if`: walk it transparently so it
        // neither charges nor adds a nesting level.
        if is_loop_scaffolding_span(expr.span) {
            intravisit::walk_expr(self, expr);
            return;
        }
        let ExprKind::If(condition, then_branch, else_branch) = expr.kind else {
            return;
        };
        let generated = is_generated(expr.span);
        self.record_side_effects(expr, generated);
        let event = if is_else_branch {
            CcEvent::Hybrid
        } else {
            CcEvent::StructuralNested
        };
        {
            let mut scope = NestingScope::enter(self, event, generated);
            // Walk through the guard so the branch contents see the nesting
            // level it pushed; the reborrow ends when the block does.
            let visitor: &mut Self = &mut scope;
            visitor.visit_expr(condition);
            visitor.visit_expr(then_branch);
        }
        let Some(else_expr) = else_branch else {
            return;
        };
        if let ExprKind::If(..) = else_expr.kind {
            self.visit_if(else_expr, true);
            return;
        }
        let else_generated = is_generated(else_expr.span);
        self.record_side_effects(else_expr, else_generated);
        let mut scope = NestingScope::enter(self, CcEvent::Hybrid, else_generated);
        let visitor: &mut Self = &mut scope;
        visitor.visit_expr(else_expr);
    }
}
