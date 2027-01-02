//! Helpers for working with HIR constructs shared across Whitaker lints.

use std::collections::HashSet;

use rustc_ast::AttrStyle;
use rustc_hir as hir;
use rustc_hir::attrs::AttributeKind as HirAttributeKind;
use rustc_lint::LateContext;
use rustc_span::Span;
use whitaker_common::{Attribute, AttributeKind, AttributePath, SpanRecoveryFrame};

pub mod async_body;

pub mod cfg_test;

pub mod item_path;

pub mod method_body;

pub mod node_origin;

mod rstest_companion;

pub mod sonar;

pub mod written_type;

pub use async_body::async_fn_body;
pub use cfg_test::is_cfg_test_attribute;
pub use item_path::crate_anchored_path;
pub use rstest_companion::collect_rstest_companion_test_functions;
pub use sonar::{BooleanCharges, boolean_charges, classify_expr};

/// Returns the body span for an inline or file-backed module.
///
/// The helper mirrors the idiom used by multiple lints: prefer the inner
/// module span when present, otherwise fall back to the definition span, and
/// finally the item span. Callers may further adjust the returned span (for
/// example, shrink it to the opening brace) depending on their diagnostic
/// needs.
#[must_use]
pub fn module_body_span<'tcx>(
    cx: &LateContext<'tcx>,
    item: &'tcx hir::Item<'tcx>,
    module: &hir::Mod<'tcx>,
) -> Span {
    let inner = module.spans.inner_span;
    if !inner.is_dummy() {
        return inner;
    }

    let def_span = cx.tcx.def_span(item.owner_id.to_def_id());
    if !def_span.is_dummy() {
        return def_span;
    }

    item.span
}

/// Produces the span covering the module header (`mod foo {`).
#[must_use]
pub fn module_header_span(item_span: Span, ident_span: Span) -> Span {
    item_span.with_hi(ident_span.hi())
}

/// Returns whether any HIR attribute resolves to a recognized test marker.
#[must_use]
pub fn has_test_like_hir_attributes(
    attrs: &[hir::Attribute],
    additional: &[AttributePath],
) -> bool {
    attrs
        .iter()
        .filter_map(attribute_from_hir)
        .any(|attribute| attribute.is_test_like_with(additional))
}

/// Internal iterator over a `Span` callsite chain.
///
/// The walk yields the original span first, then follows `source_callsite()`
/// while the current span still comes from expansion. It stops when it reaches
/// a dummy span, a non-expansion span, or a callsite that is dummy or makes no
/// progress.
fn walk_span_chain(start: Span) -> impl Iterator<Item = Span> {
    let mut current = Some(start);

    std::iter::from_fn(move || {
        let span = current?;
        if span.is_dummy() {
            current = None;
            return None;
        }

        current = if span.from_expansion() {
            let next = span.source_callsite();
            if next.is_dummy() || next == span {
                None
            } else {
                Some(next)
            }
        } else {
            None
        };

        Some(span)
    })
}

/// Collects ordered [`SpanRecoveryFrame`] values for a `rustc_span::Span`.
///
/// The first frame is always the original span when it is not dummy. Later
/// frames follow the `source_callsite()` chain produced by `walk_span_chain`,
/// preserving each yielded span together with its `from_expansion()` state in a
/// [`SpanRecoveryFrame`].
///
/// The walk stops when it reaches a dummy span, a user-editable span, or a
/// `source_callsite()` value that is dummy or makes no further progress.
#[must_use]
pub fn span_recovery_frames(span: Span) -> Vec<SpanRecoveryFrame<Span>> {
    walk_span_chain(span)
        .map(|current| SpanRecoveryFrame::new(current, current.from_expansion()))
        .collect()
}

/// Recovers the first user-editable HIR span from a macro expansion chain.
#[must_use]
pub fn recover_user_editable_hir_span(span: Span) -> Option<Span> {
    walk_span_chain(span).find(|current| !current.from_expansion())
}

fn attribute_from_hir(attr: &hir::Attribute) -> Option<Attribute> {
    Some(Attribute::new(attribute_path(attr)?, attribute_kind(attr)))
}

fn attribute_path(attr: &hir::Attribute) -> Option<AttributePath> {
    let hir::Attribute::Unparsed(_) = attr else {
        return None;
    };

    let mut names = attr.path().into_iter().map(|symbol| symbol.to_string());
    let first = names.next()?;
    Some(AttributePath::new(std::iter::once(first).chain(names)))
}

fn attribute_kind(attr: &hir::Attribute) -> AttributeKind {
    match attribute_style(attr) {
        AttrStyle::Inner => AttributeKind::Inner,
        AttrStyle::Outer => AttributeKind::Outer,
    }
}

fn attribute_style(attr: &hir::Attribute) -> AttrStyle {
    match attr {
        hir::Attribute::Unparsed(item) => item.style,
        hir::Attribute::Parsed(HirAttributeKind::DocComment { style, .. }) => *style,
        hir::Attribute::Parsed(_) => AttrStyle::Outer,
    }
}

/// Collects all functions that the `rustc --test` harness identifies as tests.
///
/// The test harness synthesizes a sibling `const` descriptor with the same name
/// and source span as each test function. This function performs a single flat
/// scan over the crate's free items — every non-associated item in every module
/// — and pairs each function with a distinct const that has an equal name and a
/// `source_equal` span.
///
/// The scan deliberately checks neither parent module equality, nor the const
/// item's type, nor module grouping: it trusts only the name-and-span pairing
/// that the harness emits. Associated and foreign items are not visited. rstest
/// companion modules are handled separately by
/// [`collect_rstest_companion_test_functions`].
///
/// # Complexity
///
/// The scan visits every free item once to collect candidates, costing `O(I)`
/// for `I` free items, then matches functions against consts in `O(F × D)` for
/// `F` candidate functions and `D` candidate consts. The inner search stops at
/// the first match, so the total is `O(I + F × D)`.
#[must_use]
pub fn collect_harness_test_functions(cx: &LateContext<'_>) -> HashSet<hir::HirId> {
    let mut descriptors: Vec<(rustc_span::Symbol, Span, hir::HirId)> = Vec::new();
    let mut candidate_fns: Vec<(hir::HirId, rustc_span::Symbol, Span)> = Vec::new();

    for item_id in cx.tcx.hir_crate_items(()).free_items() {
        let item = cx.tcx.hir_item(item_id);
        let Some(ident) = item.kind.ident() else {
            continue;
        };

        match item.kind {
            hir::ItemKind::Const(..) => {
                descriptors.push((ident.name, item.span, item.hir_id()));
            }
            hir::ItemKind::Fn { .. } => {
                candidate_fns.push((item.hir_id(), ident.name, item.span));
            }
            _ => {}
        }
    }

    candidate_fns
        .into_iter()
        .filter(|(fn_id, name, span)| {
            descriptors.iter().any(|(desc_name, desc_span, desc_id)| {
                desc_id != fn_id && *desc_name == *name && desc_span.source_equal(*span)
            })
        })
        .map(|(hir_id, ..)| hir_id)
        .collect()
}

#[cfg(test)]
mod hygiene_test_support;

#[cfg(test)]
mod tests;
