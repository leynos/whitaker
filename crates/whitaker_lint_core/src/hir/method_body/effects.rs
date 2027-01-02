//! Side-effect recording for the body walker.
//!
//! Field accesses, whole-`self` uses, direct method calls and foreign
//! references are recorded here, apart from the control-flow walk. The split
//! keeps the visitor's core file within the module size limit and groups the
//! cohesion observations that 6.2.4 D-11 and D-5 define. The walk is shared, so
//! `brain_trait` records the same foreign references into its profile builder
//! even though trait metrics do not consume foreign reach.

use rustc_hir::{self as hir, Expr, ExprKind, PathSegment, QPath, def::Res, def_id::LOCAL_CRATE};
use rustc_span::Ident;

use super::{
    MethodVisitor,
    self_call::{is_self_path, self_assoc_call},
};
use crate::{
    brain_trust::ForeignReference,
    decomposition::domain_of,
    hir::written_type::{anchored_key, flatten_written_type},
};

impl MethodVisitor<'_, '_> {
    /// Record the written type of a `let` binding, when it has one.
    ///
    /// Only written annotations are recorded: an inferred type would need
    /// typeck results, which the profile deliberately avoids.
    pub(super) fn record_written_local_type(
        &mut self,
        annotation: Option<&hir::Ty<'_>>,
        generated: bool,
    ) {
        let Some(written) = annotation else {
            return;
        };
        for name in flatten_written_type(written) {
            self.sinks.on_local_type(&name, generated);
        }
    }

    /// Record field accesses, whole-`self` uses, method calls and foreign
    /// references.
    pub(super) fn record_side_effects(&mut self, expr: &Expr<'_>, generated: bool) {
        if let Some((name, receiver)) = self_assoc_call(expr) {
            // `Self::helper(self)` is a direct call between the subject's own
            // methods, the same cohesion edge as `self.helper()`. Resolving an
            // arbitrary receiver would need `typeck_results`, which phase two
            // cannot read, so only the syntactic `Self` form is recorded.
            // The receiver is consumed by the call, so it must not also count
            // as a whole-`self` use: that synthetic record would join the
            // caller to unrelated methods that use whole `self`.
            self.consumed_self.insert(receiver.hir_id);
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
    /// component (6.2.4 D-11).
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
            | hir::def::DefKind::AssocTy => anchored_key(self.cx, def_id),
            _ => anchored_key(self.cx, self.cx.tcx.opt_parent(def_id).unwrap_or(def_id)),
        };
        let domain = domain_of(&key).unwrap_or_else(|| key.clone());
        let reference = ForeignReference::foreign(&key, &domain, generated);
        self.sinks.on_foreign_reference(&reference, self.foreign);
    }
}
