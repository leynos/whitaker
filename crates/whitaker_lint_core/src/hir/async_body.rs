//! Selection of the authored block inside an `async fn` body.
//!
//! An `async fn` hides its authored block inside a compiler-synthesized
//! coroutine closure, so a lint that scores or walks the body must unwrap it
//! first. The shape mirrors pinned Clippy's `get_async_fn_body` and must be
//! rechecked whenever the rustc pin changes.

use rustc_hir::{
    Block,
    Body,
    Closure,
    ClosureKind,
    CoroutineDesugaring,
    CoroutineKind,
    Expr,
    ExprKind,
};
use rustc_lint::LateContext;

/// Unwrap the authored block of an `async fn` body.
///
/// Returns `None` when the body does not have the expected coroutine-wrapper
/// shape, matching pinned Clippy's refusal to score an unexpected lowering.
///
/// # Examples
///
/// ```ignore
/// if let Some(root) = async_fn_body(cx, body) {
///     visitor.visit_expr(root);
/// }
/// ```
#[must_use]
pub fn async_fn_body<'tcx>(
    cx: &LateContext<'tcx>,
    body: &'tcx Body<'tcx>,
) -> Option<&'tcx Expr<'tcx>> {
    if let ExprKind::Closure(&Closure {
        body: coroutine_body,
        kind: ClosureKind::Coroutine(CoroutineKind::Desugared(CoroutineDesugaring::Async, _)),
        ..
    }) = body.value.kind
        && let ExprKind::Block(
            Block {
                expr:
                    Some(Expr {
                        kind: ExprKind::DropTemps(inner),
                        ..
                    }),
                ..
            },
            _,
        ) = cx.tcx.hir_body(coroutine_body).value.kind
    {
        Some(inner)
    } else {
        None
    }
}
