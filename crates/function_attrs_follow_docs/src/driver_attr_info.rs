//! Source-order information for the attributes attached to one function item.

use rustc_ast::{AttrStyle, attr::AttributeExt};
use rustc_attr_ir::{Attribute as HirAttribute, AttributeKind};
use rustc_span::Span;
use whitaker_lint_core::{
    hir::{attribute_doc_str, lint_check_spans},
    recover_user_editable_hir_span,
};

use super::OrderedAttribute;

/// One user-written attribute, with the spans needed to order and report it.
pub(super) struct AttrInfo {
    pub(super) span: Span,
    pub(super) user_editable_span: Option<Span>,
    pub(super) is_doc: bool,
    pub(super) is_outer: bool,
}

impl AttrInfo {
    /// Create attribute info for each user-written attribute an HIR attribute
    /// stands for.
    ///
    /// Returns nothing for compiler-generated attributes that don't correspond
    /// to user-written code (e.g., inline hints from derive macros).
    ///
    /// # Behaviour
    ///
    /// User-written attributes are represented as tool or derive-helper
    /// attributes (regular attributes like `#[inline]`) or `DocComment` (doc
    /// comments like `///` or `//!`). These have source spans pointing to
    /// actual code locations and are processed by this lint.
    ///
    /// `Parsed` variants with a recoverable user-written span (for example
    /// `Inline` and `MustUse`; see `parsed_attribute_span` for the full
    /// whitelist) are processed like their unparsed equivalents, so
    /// attributes the compiler eagerly parses still participate in
    /// ordering. Parsed kinds without a recoverable span yield nothing
    /// and are excluded: they are compiler-internal summaries whose
    /// locations would produce misleading diagnostics.
    ///
    /// See `ui/pass_derive_macro_generated.rs` for the regression test covering
    /// compiler-generated attribute handling.
    pub(super) fn all_from_hir(attr: &HirAttribute) -> Vec<Self> {
        // User-written attributes are tool or derive-helper attributes, or a
        // parsed AttributeKind (including DocComment) whose original attribute
        // span is recoverable. Parsed kinds without a recoverable span (for
        // example `#[cold]`) cannot participate in ordering. rustc folds every
        // lint-level attribute on an item into one parsed `LintCheck`, so that
        // kind stands for one attribute per distinct attribute span.
        let spans = match attr {
            HirAttribute::Tool { item, .. } | HirAttribute::DeriveHelper(item) => vec![item.span],
            HirAttribute::Parsed(AttributeKind::LintCheck(checks)) => lint_check_spans(checks),
            HirAttribute::Parsed(kind) => parsed_attribute_span(kind).into_iter().collect(),
        };

        spans
            .into_iter()
            .filter_map(|span| Self::from_span(attr, span))
            .collect()
    }

    /// Build attribute info for the attribute written at `span`.
    fn from_span(attr: &HirAttribute, span: Span) -> Option<Self> {
        // Dummy spans indicate compiler-generated code without source location.
        if span.is_dummy() {
            return None;
        }

        // Attributes whose span carries an expansion context were inserted by
        // a macro rather than written at that position; the user cannot
        // reorder them, and their recovered call-site span would misattribute
        // an enclosing item's attribute (for example `#[async_trait]`) to
        // every item the macro emits.
        if span.from_expansion() {
            return None;
        }

        let is_doc = attribute_doc_str(attr).is_some();
        let is_outer = attr
            .doc_resolution_scope()
            .is_none_or(|style| matches!(style, AttrStyle::Outer));
        let user_editable_span = recover_user_editable_hir_span(span);

        Some(Self {
            span,
            user_editable_span,
            is_doc,
            is_outer,
        })
    }

    /// Build the record of an outer attribute recovered from source text.
    ///
    /// Such an attribute is an attribute-macro invocation that rustc consumed
    /// before HIR, so it is never documentation and its span is the one the
    /// user wrote.
    pub(super) const fn hidden(span: Span) -> Self {
        Self {
            span,
            user_editable_span: Some(span),
            is_doc: false,
            is_outer: true,
        }
    }

    /// Returns a source-order key using callsite spans for macro expansions.
    ///
    /// This normalizes the locations so reordered HIR attributes sort by the
    /// original source positions.
    pub(super) fn source_order_key(&self) -> (rustc_span::BytePos, rustc_span::BytePos) {
        let span = self.user_editable_span.unwrap_or(self.span);
        (span.lo(), span.hi())
    }

    /// Return the span that can be edited in user-written source.
    pub(super) const fn user_editable_span(&self) -> Option<Span> { self.user_editable_span }
}

impl OrderedAttribute for AttrInfo {
    fn is_outer(&self) -> bool { self.is_outer }

    fn is_doc(&self) -> bool { self.is_doc }

    fn span(&self) -> Span { self.span }
}

/// Recover the source span of a parsed attribute kind.
///
/// rustc migrates built-in attributes from `Unparsed` to parsed
/// `AttributeKind` variants nightly by nightly. There is no uniform span
/// accessor on the parsed representation, so the user-visible span is
/// recovered per kind via this whitelist. Kinds outside the whitelist
/// return `None` and are excluded from ordering checks: some carry no
/// span at all (for example `Cold` and `Used`), while others (such as
/// `AllowInternalUnsafe` and `Deprecated`) do carry a span but are
/// deliberately not recovered until the ordering check needs them. Only
/// variants whose shape is identical on the currently supported nightlies
/// are matched; further kinds can be added as the pin advances.
pub(super) const fn parsed_attribute_span(kind: &AttributeKind) -> Option<Span> {
    match kind {
        AttributeKind::DocComment { span, .. }
        | AttributeKind::Ignore { span, .. }
        | AttributeKind::Inline(_, span)
        | AttributeKind::MustUse { span, .. }
        | AttributeKind::Naked(span)
        | AttributeKind::NoMangle(span)
        | AttributeKind::Optimize(_, span)
        | AttributeKind::TargetFeature {
            attr_span: span, ..
        }
        | AttributeKind::TrackCaller(span) => Some(*span),
        _ => None,
    }
}
