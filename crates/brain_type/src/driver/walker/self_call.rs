//! Predicates for the subject's own receiver and direct self calls.
//!
//! Both predicates work on syntax alone: a `self` path cannot be shadowed, and
//! the explicit `Self` form needs no typeck result, which phase two cannot
//! read from `check_crate_post`.

use rustc_hir::{Expr, ExprKind, QPath, Ty, TyKind, def::Res};
use rustc_span::Symbol;

/// The method name of a `Self::method(self, ...)` call, if `expr` is one.
///
/// Only the explicit `Self` associated call is recognized: its first argument
/// is a syntactic `self`, so no typeck result is needed. Calls through another
/// value cannot be resolved at crate-post time and are out of scope.
pub(super) fn self_assoc_call_name(expr: &Expr<'_>) -> Option<Symbol> {
    let ExprKind::Call(callee, arguments) = expr.kind else {
        return None;
    };
    let ExprKind::Path(QPath::TypeRelative(self_ty, segment)) = callee.kind else {
        return None;
    };
    if !is_self_ty(self_ty) || !arguments.first().is_some_and(is_self_path) {
        return None;
    }
    Some(segment.ident.name)
}

/// Report whether a type is the implicit `Self` of the current impl.
const fn is_self_ty(ty: &Ty<'_>) -> bool {
    matches!(
        ty.kind,
        TyKind::Path(QPath::Resolved(None, path))
            if matches!(
                path.res,
                Res::SelfTyAlias { .. } | Res::SelfTyParam { .. }
            )
    )
}

/// Report whether `expr` is the receiver `self`.
///
/// `self` cannot be shadowed in an expression path, so a path whose last
/// segment is spelled `self` is the receiver. Field and method names are
/// distinct identifier spaces, so this cannot confuse `self.self`.
pub(super) fn is_self_path(expr: &Expr<'_>) -> bool {
    matches!(
        expr.kind,
        ExprKind::Path(QPath::Resolved(None, path))
            if path.segments.last().is_some_and(|segment| segment.ident.name.as_str() == "self")
    )
}
