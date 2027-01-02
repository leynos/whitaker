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
use rustc_hir::{Expr, Node, Stmt, def_id::LocalDefId, intravisit::Visitor};
use rustc_lint::LateContext;
use rustc_middle::{hir::nested_filter::OnlyBodies, ty::TyCtxt};
use whitaker_common::{
    brain_type_metrics::ForeignReferenceSet,
    decomposition_advice::MethodProfileBuilder,
    lcom4::MethodInfo,
};
use whitaker_lint_core::{
    brain_trust::{HasSinks, MethodDeclaration, MethodSinks},
    hir::{
        async_fn_body,
        sonar_walk::{self, SonarWalker},
    },
};

mod effects;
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

    /// Charge one expression through the shared Sonar walk.
    fn visit_expr(&mut self, expr: &'v Expr<'v>) { sonar_walk::visit_expr(self, expr); }

    /// Charge one statement through the shared Sonar walk.
    fn visit_stmt(&mut self, stmt: &'v Stmt<'v>) { sonar_walk::visit_stmt(self, stmt); }
}

impl<'v> SonarWalker<'v> for MethodVisitor<'_, 'v> {
    /// Borrow the boolean nodes already charged at an ancestor.
    fn charged_boolean(&mut self) -> &mut std::collections::HashSet<hir::HirId> {
        &mut self.charged_boolean
    }

    /// Record field, call and foreign-reference effects.
    fn observe_expr(&mut self, expr: &'v Expr<'v>, generated: bool) {
        self.record_side_effects(expr, generated);
    }

    /// Record a binding's written type.
    fn observe_local(&mut self, local: &'v hir::LetStmt<'v>, generated: bool) {
        self.record_written_local_type(local.ty, generated);
    }
}
