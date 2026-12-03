//! Dylint driver bootstrap for the single-binding paragraph lint.
//!
//! The pass runs once per function, closure, and coroutine body. Roadmap item
//! 8.3.1 establishes the crate and its statement I/O model, so the pass still
//! emits no diagnostics; the backward slice and diagnostics follow in later
//! milestones. The computed model is always lowered and is written out only
//! when the UI harness sets the summary variable.

mod summary;

use log::debug;
use rustc_hir as hir;
use rustc_lint::{LateContext, LateLintPass};
use rustc_span::Span;
use whitaker_lint_core::testing::summary::append_summary_if_requested;

use crate::stmt_io;

/// The lint's slug, used for diagnostic logging.
const LINT_NAME: &str = "single_binding_paragraph";

/// Internal test-only hook used by the UI harness to observe the model.
///
/// The lint remains diagnostic-silent for users. When this variable is set by
/// tests, crate-post writes an append-only summary so the harness can verify
/// that the pass lowered real rustc bodies into statement facts.
const STATEMENT_IO_SUMMARY_ENV: &str = "WHITAKER_SINGLE_BINDING_PARAGRAPH_STMT_IO_SUMMARY";

mod declaration {
    //! Dylint lint declaration and registration glue.
    //!
    //! `impl_late_lint!` expands to the Dylint ABI entry point and the
    //! `impl_lint_pass!` accessor, neither of which has a source location that
    //! could carry documentation. Isolating the invocation keeps the
    //! expectation scoped to exactly those generated items.

    #![expect(
        missing_docs,
        reason = "dylint_linting macro expansion emits items with no documentable source location"
    )]

    use super::SingleBindingParagraph;

    dylint_linting::impl_late_lint! {
        /// Warns when contiguous statements compute a single binding.
        pub SINGLE_BINDING_PARAGRAPH,
        Warn,
        "contiguous statements that compute one binding could be extracted",
        SingleBindingParagraph::default()
    }
}

pub use declaration::SINGLE_BINDING_PARAGRAPH;

/// Lint pass bootstrap for single-binding paragraph detection.
#[derive(Default)]
pub struct SingleBindingParagraph {
    summary: String,
}

/// Reports whether the lint is allowed at the body's item.
///
/// Lowering asks the compiler's `ExprUseVisitor` to walk the body, and an
/// internal compiler error there cannot be contained. Honouring `allow` gives
/// users a kill switch even though the pass emits no diagnostics.
fn is_allowed(cx: &LateContext<'_>, def_id: hir::def_id::LocalDefId) -> bool {
    let hir_id = cx.tcx.local_def_id_to_hir_id(def_id);
    cx.tcx
        .lint_level_spec_at_node(SINGLE_BINDING_PARAGRAPH, hir_id)
        .is_allow()
}

impl<'tcx> LateLintPass<'tcx> for SingleBindingParagraph {
    // The signature is fixed by rustc's `LateLintPass` trait (2026-11-30), so
    // the argument count below cannot be reduced.
    // @codescene(disable:"Excess Number of Function Arguments")
    /// Lowers the body's statement I/O facts and records their rendering.
    ///
    /// The pass emits no diagnostics in this milestone; the rendering is kept
    /// so the UI harness can observe the model when it sets the summary hook.
    fn check_fn(
        &mut self,
        cx: &LateContext<'tcx>,
        kind: hir::intravisit::FnKind<'tcx>,
        _decl: &'tcx hir::FnDecl<'tcx>,
        body: &'tcx hir::Body<'tcx>,
        _span: Span,
        def_id: hir::def_id::LocalDefId,
    ) {
        if is_allowed(cx, def_id) {
            return;
        }
        let blocks = stmt_io::lower_body(cx, body, def_id);
        let body_kind = body_kind(cx, kind, def_id);
        self.summary
            .push_str(&summary::render_body(cx, body_kind, &blocks));
    }

    /// Writes the accumulated summary when the UI harness requested one.
    fn check_crate_post(&mut self, _cx: &LateContext<'tcx>) {
        if let Err(error) = append_summary_if_requested(STATEMENT_IO_SUMMARY_ENV, &self.summary) {
            debug!(
                target: LINT_NAME,
                "failed to write statement I/O summary: {error}",
            );
        }
    }
}

/// Returns the kind token used in a body header.
fn body_kind(
    cx: &LateContext<'_>,
    kind: hir::intravisit::FnKind<'_>,
    def_id: hir::def_id::LocalDefId,
) -> &'static str {
    match kind {
        hir::intravisit::FnKind::ItemFn(..) => "fn",
        hir::intravisit::FnKind::Method(..) => "method",
        hir::intravisit::FnKind::Closure => closure_kind(cx, def_id),
    }
}

/// Returns the kind token for a closure-like body.
fn closure_kind(cx: &LateContext<'_>, def_id: hir::def_id::LocalDefId) -> &'static str {
    let hir::Node::Expr(expr) = cx.tcx.hir_node(cx.tcx.local_def_id_to_hir_id(def_id)) else {
        return "closure";
    };
    let hir::ExprKind::Closure(closure) = expr.kind else {
        return "closure";
    };
    match closure.kind {
        hir::ClosureKind::Closure => "closure",
        hir::ClosureKind::Coroutine(_) => "coroutine",
        hir::ClosureKind::CoroutineClosure(_) => "coroutine-closure",
    }
}
