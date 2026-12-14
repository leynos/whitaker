//! Lint crate enforcing capability-based filesystem access by forbidding
//! `std::fs` operations.

use log::{debug, info};
use rustc_hir as hir;
use rustc_hir::AmbigArg;
use rustc_lint::{LateContext, LateLintPass};
use rustc_middle::ty;
use rustc_span::{Span, sym};
use whitaker_common::{
    SimplePath,
    i18n::{Localizer, get_localizer_for_lint},
};
use whitaker_lint_core::SharedConfig;

use crate::{
    config::{LINT_NAME, load_configuration},
    diagnostics::{emit_config_issues, emit_diagnostic},
    exclusion::PathExclusions,
    usage::{StdFsUsage, classify_def_id, classify_qpath, classify_res, label_is_std_fs},
};

/// Lint pass that tracks localization and exclusion state while checking
/// `std::fs` usage.
pub struct NoStdFsOperations {
    localizer: Localizer,
    excluded: bool,
    path_exclusions: PathExclusions,
}

impl Default for NoStdFsOperations {
    fn default() -> Self {
        Self {
            localizer: Localizer::new(None),
            excluded: false,
            path_exclusions: PathExclusions::default(),
        }
    }
}

mod declaration {
    //! Dylint lint declaration and registration glue.
    //!
    //! `impl_late_lint!` expands to the Dylint ABI entry point and the
    //! `impl_lint_pass!` accessor, neither of which has a source location that
    //! could carry documentation. Isolating the invocation keeps the expectation
    //! scoped to exactly those generated items.

    #![expect(
        missing_docs,
        reason = "dylint_linting macro expansion emits items with no documentable source location"
    )]

    use super::NoStdFsOperations;

    dylint_linting::impl_late_lint! {
        /// Denies direct `std::fs` use that bypasses the capability policy.
        pub NO_STD_FS_OPERATIONS,
        Deny,
        "std::fs operations bypass Whitaker's capability-based filesystem policy",
        NoStdFsOperations::default()
    }
}

pub use declaration::NO_STD_FS_OPERATIONS;

impl<'tcx> LateLintPass<'tcx> for NoStdFsOperations {
    fn check_crate(&mut self, cx: &LateContext<'tcx>) {
        let shared_config = SharedConfig::load();
        self.localizer = get_localizer_for_lint(LINT_NAME, shared_config.locale());

        let loaded = load_configuration();
        emit_config_issues(cx, &loaded.issues, &self.localizer);
        let config = loaded.config;
        let crate_name_sym = cx.tcx.crate_name(rustc_hir::def_id::LOCAL_CRATE);
        let crate_name = crate_name_sym.as_str();

        self.excluded = config.is_excluded(crate_name);
        self.path_exclusions = config.path_exclusions();

        if self.excluded {
            info!(
                target: LINT_NAME,
                "crate `{crate_name}` is excluded from no_std_fs_operations lint"
            );
        } else if !self.path_exclusions.is_empty() {
            debug!(
                target: LINT_NAME,
                "crate `{crate_name}` has module-path exclusions configured for no_std_fs_operations"
            );
        }
    }

    /// Classify resolved imports and emit diagnostics for `std::fs` usages.
    ///
    /// Excluded crates are skipped, as are non-`use` items; each resolved item
    /// in a use tree is classified at the import's span.
    fn check_item(&mut self, cx: &LateContext<'tcx>, item: &'tcx hir::Item<'tcx>) {
        if self.should_skip() {
            return;
        }
        if let hir::ItemKind::Use(tree) = item.kind {
            let mut leaves = Vec::new();
            collect_use_leaves(&tree, &mut leaves);
            for (span, res) in leaves {
                let site = LintSite {
                    hir_id: item.hir_id(),
                    span,
                };
                let usage = classify_res(cx, res);
                self.emit_optional(cx, site, usage);
            }
        }
    }

    /// Classify path, struct-construction, and method-call expressions.
    ///
    /// Excluded crates and unrelated expression kinds are ignored. Method
    /// calls use their resolved definition first, then inspect the receiver
    /// type when resolution did not identify a `std::fs` operation.
    fn check_expr(&mut self, cx: &LateContext<'tcx>, expr: &'tcx hir::Expr<'tcx>) {
        if self.should_skip() {
            return;
        }
        let site = LintSite {
            hir_id: expr.hir_id,
            span: expr.span,
        };
        match &expr.kind {
            hir::ExprKind::Path(qpath) => {
                let usage = classify_qpath(cx, qpath, expr.hir_id);
                self.emit_optional(cx, site, usage);
            }
            hir::ExprKind::Struct(qpath, ..) => {
                let usage = classify_qpath(cx, qpath, expr.hir_id);
                self.emit_optional(cx, site, usage);
            }
            hir::ExprKind::MethodCall(segment, receiver, ..) => {
                let mut usage = cx
                    .typeck_results()
                    .type_dependent_def_id(expr.hir_id)
                    .and_then(|def_id| classify_def_id(cx, def_id));

                if usage.is_none() {
                    usage = Self::receiver_usage_for_method(cx, receiver, segment.ident.as_str());
                }

                self.emit_optional(cx, site, usage);
            }
            _ => {}
        }
    }

    /// Classify path types and emit a diagnostic for a resolved `std::fs` use.
    ///
    /// Excluded crates and non-path type expressions are ignored.
    fn check_ty(&mut self, cx: &LateContext<'tcx>, ty: &'tcx hir::Ty<'tcx, AmbigArg>) {
        if self.should_skip() {
            return;
        }
        if let hir::TyKind::Path(qpath) = &ty.kind {
            let usage = classify_qpath(cx, qpath, ty.hir_id);
            self.emit_optional(
                cx,
                LintSite {
                    hir_id: ty.hir_id,
                    span: ty.span,
                },
                usage,
            );
        }
    }
}

/// Collects the span and resolution of each leaf import beneath `tree`.
///
/// Nested imports (`use std::{fs, io}`) stay grouped in HIR from
/// `nightly-2026-11-05`; earlier nightlies lowered each leaf to its own item.
/// Walking the leaves keeps one diagnostic anchored at each imported path.
fn collect_use_leaves(tree: &hir::UseTree<'_>, leaves: &mut Vec<(Span, hir::def::Res)>) {
    match tree.kind {
        hir::UseKind::Nested { items } => {
            for (child, ..) in items {
                collect_use_leaves(child, leaves);
            }
        }
        hir::UseKind::Single(_) | hir::UseKind::Glob => {
            leaves.extend(
                tree.prefix
                    .res
                    .present_items()
                    .map(|res| (tree.prefix.span, res)),
            );
        }
    }
}

/// The HIR location of a candidate `std::fs` usage.
///
/// Bundling the node's `HirId` with its span keeps `emit_optional` to a single
/// site argument: the `HirId` resolves the enclosing module path and the span
/// anchors the emitted diagnostic.
#[derive(Clone, Copy)]
struct LintSite {
    hir_id: hir::HirId,
    span: Span,
}

impl NoStdFsOperations {
    /// Centralizes exclusion logic for all lint pass methods.
    #[inline]
    const fn should_skip(&self) -> bool { self.excluded }

    /// Emit a diagnostic when the site contains a recognized filesystem use.
    fn emit_optional(&self, cx: &LateContext<'_>, site: LintSite, usage: Option<StdFsUsage>) {
        if self.should_skip() {
            return;
        }
        let Some(detected) = usage else {
            return;
        };
        // Resolve the enclosing item's path only for genuine `std::fs` hits
        // (rare), and only when path exclusions are configured, so the common
        // path pays no lookup cost.
        if self.is_path_excluded(cx, site.hir_id) {
            return;
        }
        self.emit(cx, site.span, &detected);
    }

    /// Returns `true` when the item enclosing `hir_id` falls within a
    /// configured `excluded_paths` entry.
    fn is_path_excluded(&self, cx: &LateContext<'_>, hir_id: hir::HirId) -> bool {
        if self.path_exclusions.is_empty() {
            return false;
        }
        self.path_exclusions
            .excludes(&enclosing_item_path(cx, hir_id))
    }

    /// Emit the diagnostic for a detected standard filesystem operation.
    fn emit(&self, cx: &LateContext<'_>, span: Span, usage: &StdFsUsage) {
        emit_diagnostic(cx, span, usage, &self.localizer);
    }

    /// Infer a filesystem operation from a method receiver's standard type.
    ///
    /// Returns `None` for non-ADT receivers, types outside `std`, or standard
    /// types outside `std::fs`; otherwise returns the qualified operation label.
    fn receiver_usage_for_method(
        cx: &LateContext<'_>,
        receiver: &hir::Expr<'_>,
        method: &str,
    ) -> Option<StdFsUsage> {
        let ty = cx.typeck_results().expr_ty(receiver).peel_refs();

        let ty::Adt(adt, _) = ty.kind() else {
            return None;
        };

        let def_id = adt.did();
        if cx.tcx.crate_name(def_id.krate) != sym::std {
            return None;
        }

        let label = cx.tcx.def_path_str(def_id);
        if !label_is_std_fs(&label) {
            return None;
        }

        let operation = format!("{label}::{method}");
        Some(StdFsUsage::new(operation))
    }
}

/// Resolve the fully qualified path of the item enclosing `hir_id`.
///
/// The path is anchored at the crate identifier (for example
/// `my_app::legacy_io::reader`), matching the convention used by
/// `excluded_paths` entries. `def_path_str` renders the local crate root as the
/// `crate` keyword rather than the crate name, so the path is assembled from the
/// crate name plus the named def-path segments instead. Unnamed segments (such
/// as `impl` blocks or closures) carry no module identity and are skipped.
fn enclosing_item_path(cx: &LateContext<'_>, hir_id: hir::HirId) -> SimplePath {
    let owner = cx.tcx.hir_get_parent_item(hir_id).to_def_id();
    let def_path = cx.tcx.def_path(owner);
    let mut segments = Vec::with_capacity(def_path.data.len() + 1);
    segments.push(cx.tcx.crate_name(owner.krate).to_string());
    segments.extend(
        def_path
            .data
            .iter()
            .filter_map(|segment| segment.data.get_opt_name())
            .map(|name| name.to_string()),
    );
    SimplePath::new(segments)
}
