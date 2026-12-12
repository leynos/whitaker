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
    PathSegment,
    QPath,
    Stmt,
    StmtKind,
    def::Res,
    def_id::{LOCAL_CRATE, LocalDefId},
    intravisit::{self, Visitor},
};
use rustc_lint::LateContext;
use rustc_span::Ident;
use whitaker_common::{
    brain_type_metrics::ForeignReferenceSet,
    decomposition_advice::MethodProfileBuilder,
    lcom4::MethodInfo,
};
use whitaker_lint_core::{
    brain_trust::{CcEvent, HasSinks, MethodDeclaration, MethodSinks, NestingScope},
    hir::{
        async_fn_body,
        sonar::{classify_expr, is_loop_scaffolding_span},
    },
    is_generated,
};

mod self_call;

use self_call::{is_self_path, self_assoc_call_name};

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

/// The capture for a method whose body could not be fetched.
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
}

impl HasSinks for MethodVisitor<'_, '_> {
    fn sinks(&mut self) -> &mut MethodSinks { &mut self.sinks }
}

impl<'v> Visitor<'v> for MethodVisitor<'_, 'v> {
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

        if let Some(event) = classify_expr(expr) {
            // Only constructs that open a nesting level take a scope. A
            // `Structural` charge, a `StructuralDepth` branch (`?`) or a
            // `Fundamental` run (`&&`/`||`, labelled exits) adds its increment
            // without nesting the operands it wraps; the reference model in
            // `nesting/tests.rs` states the same rule, and the property test
            // holds the two together.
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
            return;
        }

        intravisit::walk_expr(self, expr);
    }

    fn visit_stmt(&mut self, stmt: &'v Stmt<'v>) {
        if let StmtKind::Let(local) = stmt.kind {
            let generated = is_generated(stmt.span);
            self.record_written_local_type(local.ty, generated);
            // `let ... else` charges here rather than in the expression
            // classifier: the `Let` expression node is also the condition of
            // `if let` and `while let`, where the enclosing `If` or `Loop`
            // already charges, so classifying the node itself would
            // double-count those two forms.
            if local.els.is_some() {
                let mut scope = NestingScope::enter(self, CcEvent::StructuralNested, generated);
                intravisit::walk_stmt(&mut *scope, stmt);
                return;
            }
        }
        intravisit::walk_stmt(self, stmt);
    }
}

impl<'v> MethodVisitor<'_, 'v> {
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

    /// Record the written type of a `let` binding, when it has one.
    ///
    /// Only written annotations are recorded: an inferred type would need
    /// typeck results, which the profile deliberately avoids.
    fn record_written_local_type(&mut self, annotation: Option<&hir::Ty<'_>>, generated: bool) {
        let Some(written) = annotation else {
            return;
        };
        for name in paths::flatten_written_type(written) {
            self.sinks.on_local_type(&name, generated);
        }
    }

    /// Record field accesses, whole-`self` uses, method calls and foreign
    /// references.
    fn record_side_effects(&mut self, expr: &Expr<'_>, generated: bool) {
        if let Some(name) = self_assoc_call_name(expr) {
            // `Self::helper(self)` is a direct call between the subject's own
            // methods, the same cohesion edge as `self.helper()`. Resolving an
            // arbitrary receiver would need `typeck_results`, which phase two
            // cannot read, so only the syntactic `Self` form is recorded.
            self.sinks.on_method_call(name.as_str(), generated);
        }
        match expr.kind {
            ExprKind::Field(base, ident) => {
                self.record_field_access(base, ident, generated);
            }
            ExprKind::MethodCall(segment, receiver, ..) => {
                self.record_self_method_call(segment, receiver, generated);
            }
            ExprKind::Path(QPath::Resolved(None, path)) => {
                self.record_resolved_path(expr, path.res, generated);
            }
            _ => {}
        }
    }

    /// Record a field access whose base is `self`.
    fn record_field_access(&mut self, base: &Expr<'_>, ident: Ident, generated: bool) {
        if is_self_path(base) {
            self.consumed_self.insert(base.hir_id);
            self.sinks.on_field_access(ident.name.as_str(), generated);
        }
    }

    /// Record a method call made through `self`.
    ///
    /// Only calls through `self` are recorded. Resolving an arbitrary receiver
    /// to one of this subject's methods would need `typeck_results`, which is
    /// unavailable here: phase two runs from `check_crate_post`, where no body
    /// is active and the query panics.
    fn record_self_method_call(
        &mut self,
        segment: &PathSegment<'_>,
        receiver: &Expr<'_>,
        generated: bool,
    ) {
        if is_self_path(receiver) {
            self.consumed_self.insert(receiver.hir_id);
            self.sinks
                .on_method_call(segment.ident.name.as_str(), generated);
        }
    }

    /// Record a resolved path as a whole-`self` use or a foreign reference.
    fn record_resolved_path(&mut self, expr: &Expr<'_>, res: Res, generated: bool) {
        if is_self_path(expr) {
            self.record_whole_self_use(expr, generated);
        } else if let Res::Def(..) = res {
            self.record_foreign_expr(res, generated);
        }
    }

    /// Record a whole-`self` use unless it is only a projection base.
    ///
    /// `self` in `self.field` is already recorded as a field access; counting
    /// it again as a whole-value use would join every method into one LCOM4
    /// component (D-11).
    fn record_whole_self_use(&mut self, expr: &Expr<'_>, generated: bool) {
        if !self.consumed_self.contains(&expr.hir_id) {
            self.sinks.on_whole_self_use(generated);
        }
    }

    /// Record one resolved expression path as a foreign reference.
    fn record_foreign_expr(&mut self, res: Res, generated: bool) {
        let Res::Def(kind, def_id) = res else {
            return;
        };
        if def_id.krate == LOCAL_CRATE {
            return;
        }
        let key = match kind {
            hir::def::DefKind::Struct
            | hir::def::DefKind::Enum
            | hir::def::DefKind::Union
            | hir::def::DefKind::Trait
            | hir::def::DefKind::TyAlias
            | hir::def::DefKind::AssocTy => paths::anchored_key(self.cx, def_id),
            _ => paths::anchored_key(self.cx, self.cx.tcx.opt_parent(def_id).unwrap_or(def_id)),
        };
        let domain = crate::policy::domain_of(&key).unwrap_or_else(|| key.clone());
        let reference =
            whitaker_lint_core::brain_trust::ForeignReference::foreign(&key, &domain, generated);
        self.sinks.on_foreign_reference(&reference, self.foreign);
    }
}
