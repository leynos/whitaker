//! Phase two: the deep-capture adapter.
//!
//! ADR 0015 capture rule 3 is satisfied by recorded identity: phase one
//! recorded each method's local definition index together with the `LocalDefId`
//! behind it, so phase two revisits exactly the declarations phase one counted.
//! The adapter never decides *whether* to capture; the policy's port call
//! decides that.
//!
//! The body walk itself is shared with `brain_trait` through
//! `whitaker_lint_core::hir::method_body`; this module only turns the recorded
//! definition into the declaration the walk starts from and converts the core
//! payload into the policy port's payload.

use std::collections::BTreeMap;

use rustc_hir as hir;
use rustc_hir::{Node, def_id::LocalDefId};
use rustc_lint::LateContext;
use whitaker_common::brain_type_metrics::ForeignReferenceSet;
use whitaker_lint_core::{
    brain_trust::MethodDeclaration,
    hir::{method_body::capture_body, written_type::signature_type_names},
};

use crate::policy::{CapturedMethod, DeepCapture, PhaseOneMethod};

/// The HIR-backed [`DeepCapture`] implementation.
pub(super) struct HirDeepCapture<'a, 'tcx> {
    /// The lint context phase two runs under.
    pub(super) cx: &'a LateContext<'tcx>,
    /// The `LocalDefId` behind each phase-one definition index.
    pub(super) declarations: &'a BTreeMap<u32, LocalDefId>,
}

impl DeepCapture<hir::HirId> for HirDeepCapture<'_, '_> {
    /// Walk one recorded method's body into the capture sinks.
    fn capture_method(
        &mut self,
        _subject: &hir::HirId,
        method: &PhaseOneMethod,
        foreign: &mut ForeignReferenceSet,
    ) -> CapturedMethod {
        let Some(&local_def_id) = self.declarations.get(&method.def_index) else {
            return declaration_only_capture(self.cx, method, foreign);
        };
        let Node::ImplItem(impl_item) = self.cx.tcx.hir_node_by_def_id(local_def_id) else {
            return declaration_only_capture(self.cx, method, foreign);
        };
        let hir::ImplItemKind::Fn(sig, body_id) = impl_item.kind else {
            return declaration_only_capture(self.cx, method, foreign);
        };

        let declaration =
            MethodDeclaration::new(method.name.clone(), true, signature_type_names(sig.decl));
        to_captured(capture_body(self.cx, &declaration, Some(body_id), foreign))
    }
}

/// Convert the capture core's payload into the policy port's payload.
///
/// The two types are structurally identical and deliberately separate: the core
/// is shared with `brain_trait` and the Sonar model, while the port is
/// `brain_type`'s own boundary. One conversion here keeps both honest.
fn to_captured(captured: whitaker_lint_core::brain_trust::CapturedMethod) -> CapturedMethod {
    CapturedMethod::new(
        captured.cognitive_complexity,
        captured.info,
        captured.profile,
    )
}

/// Capture a method whose body could not be fetched.
///
/// The port is infallible so the method count never diverges between the
/// phases (VP-R). A declaration-only capture contributes the method's name and
/// zero complexity, which is what a bodyless declaration contributes too.
fn declaration_only_capture(
    cx: &LateContext<'_>,
    method: &PhaseOneMethod,
    foreign: &mut ForeignReferenceSet,
) -> CapturedMethod {
    let declaration = MethodDeclaration::new(method.name.clone(), false, Vec::new());
    to_captured(capture_body(cx, &declaration, None, foreign))
}
