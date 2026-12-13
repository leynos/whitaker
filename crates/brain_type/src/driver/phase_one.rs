//! Phase one: register subjects and record their cheap per-method scalars.
//!
//! Nothing here evaluates, emits, or builds a `MethodInfo`, `MethodProfile`, or
//! any string set (ADR 0015 lifecycle table). The only work is recording a
//! declaration handle, a name, a line count and a receiver flag, so a large
//! crate stays cheap to visit.

use rustc_hir as hir;
use rustc_hir::def_id::{DefId, LOCAL_CRATE, LocalDefId};
use rustc_lint::LateContext;
use rustc_middle::ty;
use rustc_span::{Pos, Span, sym};
use whitaker_lint_core::{
    hir::{crate_anchored_path, is_cfg_test_attribute},
    is_generated,
};

use crate::policy::{
    BrainTypeSettings,
    OrderKey,
    PhaseOneMethod,
    SourcePosition,
    SubjectAccumulator,
};

/// Phase-one state for the crate being linted.
pub(super) struct PhaseOne<'a> {
    /// Where declarations and methods are recorded.
    pub(super) accumulator: &'a mut SubjectAccumulator<hir::HirId>,
    /// The resolved configuration.
    pub(super) settings: &'a BrainTypeSettings,
    /// The crate being linted, for `excluded_crates` matching.
    pub(super) crate_name: String,
}

impl PhaseOne<'_> {
    /// Record one item, whether it declares a subject or implements one.
    pub(super) fn visit_item<'tcx>(&mut self, cx: &LateContext<'tcx>, item: &hir::Item<'tcx>) {
        if self.settings.is_excluded_crate(&self.crate_name) {
            return;
        }
        match item.kind {
            hir::ItemKind::Struct(..) | hir::ItemKind::Enum(..) | hir::ItemKind::Union(..) => {
                self.register_declaration(cx, item);
            }
            hir::ItemKind::Impl(impl_block) => self.record_impl(cx, item, &impl_block),
            _ => {}
        }
    }

    /// Register a nominal type as a subject.
    ///
    /// A generated identifier is skipped entirely (D-4): a user cannot edit
    /// derive or macro output, so there is nothing to report against.
    fn register_declaration<'tcx>(&mut self, cx: &LateContext<'tcx>, item: &hir::Item<'tcx>) {
        if is_cfg_test_only(cx, item.hir_id()) || is_automatically_derived(cx, item.hir_id()) {
            return;
        }
        let Some(ident) = item.kind.ident() else {
            return;
        };
        if ident.span.is_dummy() || is_generated(ident.span) {
            return;
        }

        let def_id = item.owner_id.def_id;
        let path = crate_anchored_path(cx, def_id.to_def_id());
        if self.settings.is_excluded_path(&path) {
            return;
        }

        let order = OrderKey::new(
            path.segments().join("::"),
            ident.name.as_str(),
            source_position(cx, ident.span),
            def_id.local_def_index.as_u32(),
        );
        self.accumulator
            .record(def_id.local_def_index.as_u32())
            .declare(item.hir_id(), order);
    }

    /// Record every authored method of a local inherent or trait impl.
    fn record_impl<'tcx>(
        &mut self,
        cx: &LateContext<'tcx>,
        item: &hir::Item<'tcx>,
        impl_block: &hir::Impl<'tcx>,
    ) {
        // D-4: derive output and macro-generated impls are not authored.
        if is_unauthored_impl(cx, item, impl_block) {
            return;
        }
        // D-12: an impl compiled only under `cfg(test)` is not in the library
        // build, so counting it would make the two builds disagree.
        if is_cfg_test_only(cx, item.hir_id()) {
            return;
        }

        let Some(subject) = local_self_type(cx, item.owner_id.def_id) else {
            return;
        };
        let subject_index = subject.local_def_index.as_u32();

        for item_ref in impl_block.items {
            let impl_item = cx.tcx.hir_impl_item(*item_ref);
            if is_generated_method(impl_item) || is_cfg_test_only(cx, item_ref.hir_id()) {
                continue;
            }
            let hir::ImplItemKind::Fn(sig, _) = impl_item.kind else {
                continue;
            };
            let method = PhaseOneMethod::new(
                impl_item.owner_id.def_id.local_def_index.as_u32(),
                impl_item.ident.name.as_str(),
                line_count(cx, impl_item.span),
                has_self_receiver(&sig),
            );
            self.accumulator.record(subject_index).add_method(method);
        }
    }
}

/// Line and column of a span's start, one-based.
fn source_position(cx: &LateContext<'_>, span: Span) -> SourcePosition {
    let loc = cx.tcx.sess.source_map().lookup_char_pos(span.lo());
    SourcePosition::new(loc.line, loc.col.to_usize().saturating_add(1))
}

/// Report whether the item, or any module above it, is `cfg(test)`-only (D-12).
///
/// An `impl` written inside `#[cfg(test)] mod tests` carries no attribute of
/// its own, so the walk has to reach the module declaration; otherwise a
/// `--test` build measures methods the library build never sees and the two
/// builds disagree.
fn is_cfg_test_only(cx: &LateContext<'_>, hir_id: hir::HirId) -> bool {
    cx.tcx.hir_attrs(hir_id).iter().any(is_cfg_test_attribute)
        || cx
            .tcx
            .hir_parent_iter(hir_id)
            .any(|(parent, _)| cx.tcx.hir_attrs(parent).iter().any(is_cfg_test_attribute))
}

/// Report whether the impl is compiler-generated rather than authored (D-4).
///
/// Derive output, macro-generated impls, and anything carrying
/// `#[automatically_derived]` describe no code a user can edit, so counting
/// their methods would attribute complexity to the wrong place.
fn is_unauthored_impl(
    cx: &LateContext<'_>,
    item: &hir::Item<'_>,
    impl_block: &hir::Impl<'_>,
) -> bool {
    is_generated(item.span)
        || is_generated(impl_block.self_ty.span)
        || is_automatically_derived(cx, item.hir_id())
}

/// Report whether an impl item was generated by a `macro_rules!` expansion (D-4).
///
/// The identifier's span can be a metavariable token whose syntax context is
/// not itself an expansion, so testing it alone misses a method whose name was
/// passed through `$field:ident`. The `fn` item's own span always carries the
/// expansion mark, so either span being generated means the method is not
/// authored.
fn is_generated_method(impl_item: &hir::ImplItem<'_>) -> bool {
    is_generated(impl_item.ident.span) || is_generated(impl_item.span)
}

/// Report whether the item carries `#[automatically_derived]` (D-4).
fn is_automatically_derived(cx: &LateContext<'_>, hir_id: hir::HirId) -> bool {
    cx.tcx
        .hir_attrs(hir_id)
        .iter()
        .any(|attribute| attribute.has_name(sym::automatically_derived))
}

/// Normalize an impl's self type to the local ADT it implements.
///
/// References are peeled so `impl Trait for &Foo` merges with `Foo`.
/// Projections, primitives, foreign types and blanket impls have no local
/// declaration to attach methods to, so they contribute to no subject.
fn local_self_type(cx: &LateContext<'_>, impl_def_id: LocalDefId) -> Option<LocalDefId> {
    let ty = cx
        .tcx
        .type_of(impl_def_id)
        .instantiate_identity()
        .skip_norm_wip();
    let ty::Adt(adt, _) = ty.peel_refs().kind() else {
        return None;
    };
    let def_id: DefId = adt.did();
    if def_id.krate != LOCAL_CRATE {
        return None;
    }
    def_id.as_local()
}

/// Report whether a method takes a `self`-like receiver.
fn has_self_receiver(sig: &hir::FnSig<'_>) -> bool { sig.decl.implicit_self().has_implicit_self() }

/// Count the physical lines from a span's start through its end (D-3).
///
/// A span whose ends fall in different files is recorded as zero lines: a
/// method cannot straddle an include boundary, so the only realistic causes are
/// a macro-built span, which the provenance filter already excluded.
pub(super) fn line_count(cx: &LateContext<'_>, span: Span) -> usize {
    if span.is_dummy() {
        return 0;
    }
    let source_map = cx.tcx.sess.source_map();
    let lo = source_map.lookup_char_pos(span.lo());
    let hi = source_map.lookup_char_pos(span.hi());
    if lo.file.name != hi.file.name {
        return 0;
    }
    hi.line.saturating_sub(lo.line).saturating_add(1)
}
