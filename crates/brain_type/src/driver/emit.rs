//! Diagnostic rendering and emission.
//!
//! Emission goes through `TyCtxt::emit_node_span_lint` with the subject's
//! declaration `HirId`, so the lint level is resolved at the declaration rather
//! than at the crate root (ADR 0015 lifecycle rule 1). `LateContext::emit_span_lint`
//! is deliberately unused.
//!
//! The rendered text comes from `crate::policy::render`, which falls back to the
//! shipped English formatters when no translation exists.

use rustc_hir as hir;
use rustc_lint::LateContext;
use rustc_span::Span;
use whitaker_common::Localizer;

use super::BRAIN_TYPE;
use crate::policy::{BrainTypeFinding, render};

/// Emit one finding at its subject's declaration identifier.
pub(super) fn emit(
    cx: &LateContext<'_>,
    finding: &BrainTypeFinding<hir::HirId>,
    localizer: &Localizer,
) {
    let anchor = anchor_span(cx, finding.handle);
    let rendered = render(finding, localizer);
    let primary = rendered.primary().to_owned();
    let notes: Vec<String> = rendered.notes().to_vec();
    let help = rendered.help().to_owned();
    let hir_id = finding.handle;

    cx.tcx.emit_node_span_lint(
        BRAIN_TYPE,
        hir_id,
        anchor,
        rustc_lint::errors::DiagDecorator(move |lint| {
            lint.primary_message(primary);
            for note in notes {
                lint.span_note(anchor, note);
            }
            lint.help(help);
        }),
    );
}

/// Resolve the identifier span a finding underlines.
///
/// Falls back to the declaration's own span when the node exposes no
/// identifier, which happens only for a node shape phase one does not register.
fn anchor_span(cx: &LateContext<'_>, hir_id: hir::HirId) -> Span {
    cx.tcx
        .hir_node(hir_id)
        .ident()
        .map_or_else(|| cx.tcx.def_span(hir_id.owner), |ident| ident.span)
}
