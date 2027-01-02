//! rustc-backed driver for the macro-aware cognitive complexity lint.
//!
//! The driver runs inside Dylint's late lint pass. For every function it
//! resolves a diagnostic anchor, selects the body that Clippy would score,
//! reduces that body to the ordered event stream [`crate::policy`] expects,
//! and emits a localized diagnostic when the total exceeds the configured
//! limit.

mod anchor;
mod config;
mod diagnostic;
mod traversal;

#[cfg(test)]
mod tests;

use rustc_hir as hir;
use rustc_hir::{def::DefKind, def_id::LocalDefId, intravisit::FnKind};
use rustc_lint::{LateContext, LateLintPass};
use rustc_span::Span;
use whitaker_common::{Localizer, get_localizer_for_lint, i18n::MessageKey};
use whitaker_lint_core::SharedConfig;

use self::config::{DEFAULT_MAX_COMPLEXITY, load_configuration};

const LINT_NAME: &str = "macro_aware_cognitive_complexity";
const MESSAGE_KEY: MessageKey<'static> = MessageKey::new(LINT_NAME);

/// Lint pass enforcing the authored cognitive complexity limit.
pub struct MacroAwareCognitiveComplexity {
    max_complexity: u64,
    localizer: Localizer,
}

impl Default for MacroAwareCognitiveComplexity {
    fn default() -> Self {
        Self {
            max_complexity: DEFAULT_MAX_COMPLEXITY,
            localizer: Localizer::new(None),
        }
    }
}

mod registration {
    //! Provides the public Dylint registration for this lint.
    //!
    //! The `dylint_linting::impl_late_lint!` macro generates undocumented
    //! public registration items, so its expansion is scoped to this private
    //! module and only the documented lint static is re-exported.
    #![expect(
        missing_docs,
        reason = "dylint_linting macro expansion emits items with no documentable source location"
    )]

    use super::MacroAwareCognitiveComplexity;

    dylint_linting::impl_late_lint! {
        /// Lint flagging functions whose authored cognitive complexity exceeds
        /// the configured limit.
        pub MACRO_AWARE_COGNITIVE_COMPLEXITY,
        Warn,
        "functions should not exceed the configured authored cognitive complexity limit",
        MacroAwareCognitiveComplexity::default()
    }
}

pub use registration::MACRO_AWARE_COGNITIVE_COMPLEXITY;

/// Report whether a macro made this function or closure, rather than a person.
///
/// The anchor decides (RFC 0010 section 7.5). An attribute macro that re-emits
/// a function gives the item a generated span, but the name is still the one a
/// person wrote. A closure has no name, so a macro-made one is recognized by
/// its own span: the walker enters it, and scoring it here as well would report
/// its contents twice.
///
/// ```ignore
/// // `#[reemit] fn parse() {}`: generated item span, authored name.
/// assert!(!is_macro_made(kind, item_span, name_span), "a person wrote `parse`");
/// // A derived method: the name is the macro's own.
/// assert!(is_macro_made(kind, item_span, derived_name_span), "the derive wrote it");
/// ```
fn is_macro_made(kind: FnKind<'_>, span: Span, anchor: Span) -> bool {
    let generated_closure = matches!(kind, FnKind::Closure) && span.from_expansion();
    generated_closure || whitaker_lint_core::hir::node_origin::is_generated(anchor)
}

/// Report whether a closure's function is scored, and so counts the closure.
///
/// A closure in a `const` or a `static`, or in a function a macro wrote, has no
/// scored function around it and stays a unit of its own.
fn is_charged_to_a_function(cx: &LateContext<'_>, def_id: LocalDefId) -> bool {
    let owner = cx.tcx.typeck_root_def_id(def_id.to_def_id());
    matches!(cx.tcx.def_kind(owner), DefKind::Fn | DefKind::AssocFn)
        && cx
            .tcx
            .def_ident_span(owner)
            .is_some_and(|span| !whitaker_lint_core::hir::node_origin::is_generated(span))
}

impl<'tcx> LateLintPass<'tcx> for MacroAwareCognitiveComplexity {
    fn check_crate(&mut self, _cx: &LateContext<'tcx>) {
        self.max_complexity = load_configuration().max_complexity;
        let shared_config = SharedConfig::load();
        self.localizer = get_localizer_for_lint(LINT_NAME, shared_config.locale());
    }

    // @codescene(disable:"Excess Number of Function Arguments") LateLintPass trait signature
    // (2026-11-12)
    fn check_fn(
        &mut self,
        cx: &LateContext<'tcx>,
        kind: FnKind<'tcx>,
        _decl: &'tcx hir::FnDecl<'tcx>,
        body: &'tcx hir::Body<'tcx>,
        span: Span,
        def_id: LocalDefId,
    ) {
        let anchor = anchor::resolve(cx, kind, span, def_id);

        if is_macro_made(kind, span, anchor.span) {
            return;
        }

        // A coroutine wrapper is a closure rustc synthesizes for an `async`
        // function or block. Unlike a macro-generated body it keeps an
        // authored span, so the predicates above do not reject it; scoring it
        // would double-count the body it wraps.
        if anchor::is_coroutine_wrapper(cx, kind, def_id) {
            return;
        }

        // An authored closure is part of the function that holds it.
        if matches!(kind, FnKind::Closure) && is_charged_to_a_function(cx, def_id) {
            return;
        }

        let Some(root) = traversal::body_root(cx, body, anchor::is_async(kind)) else {
            return;
        };

        let score = traversal::score(cx, root);
        if score <= self.max_complexity {
            return;
        }

        let report = diagnostic::Report {
            span: anchor.span,
            subject: &anchor.subject,
            score,
            limit: self.max_complexity,
        };
        diagnostic::emit(cx, &report, &self.localizer);
    }
}
