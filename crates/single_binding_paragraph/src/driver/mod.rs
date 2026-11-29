//! Dylint driver bootstrap for the single-binding paragraph lint.
//!
//! The pass runs once per function, closure, and coroutine body. Roadmap item
//! 8.3.1 only establishes the crate and its statement I/O model, so the pass
//! emits no diagnostics; the backward slice and diagnostics follow in later
//! milestones.

use rustc_hir as hir;
use rustc_lint::{LateContext, LateLintPass};
use rustc_span::Span;

/// Dylint lint declaration and registration glue.
///
/// `impl_late_lint!` expands to the Dylint ABI entry point and the
/// `impl_lint_pass!` accessor, neither of which has a source location that
/// could carry documentation. Isolating the invocation keeps the expectation
/// scoped to exactly those generated items.
mod declaration {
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
        SingleBindingParagraph
    }
}

pub use declaration::SINGLE_BINDING_PARAGRAPH;

/// Lint pass bootstrap for single-binding paragraph detection.
pub struct SingleBindingParagraph;

impl<'tcx> LateLintPass<'tcx> for SingleBindingParagraph {
    fn check_fn(
        &mut self,
        _cx: &LateContext<'tcx>,
        _kind: hir::intravisit::FnKind<'tcx>,
        _decl: &'tcx hir::FnDecl<'tcx>,
        _body: &'tcx hir::Body<'tcx>,
        _span: Span,
        _def_id: hir::def_id::LocalDefId,
    ) {
    }
}
